use laravel::config::Env;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_rust_lgpd_incidents::{
    Details, Incident, LgpdIncidentsServiceProvider, Risk, assess, close, complement,
    complement_overdue, deadline, forget, notify_anpd, notify_subjects, open, overdue,
};

fn app() -> Application {
    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing"),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            ),
            ("DB_CONNECTION", "primary"),
            ("DATABASE_URL", "sqlite::memory:"),
        ]))
        .with_providers(|providers| {
            providers.add(LgpdIncidentsServiceProvider);
        })
        .refresh_database()
        .create()
}

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

#[tokio::test]
async fn deadline_skips_weekends_and_holidays() {
    app()
        .scope(async || {
            // Wednesday; Friday Nov 20 is a national holiday (Consciência Negra).
            let due = deadline(at("2026-11-18T15:00:00-03:00"))?;
            assert_eq!(due, at("2026-11-24T23:59:59.999999999-03:00"));
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn incident_lifecycle_and_overdue_checks() {
    app()
        .scope(async || {
            let details = Details {
                data_categories: Some(vec!["email".into(), "password".into()]),
                affected_subjects: Some(1200),
                ..Details::default()
            };
            let mut leak = open("Leaked backup", Some(at("2026-01-05T10:00:00Z")), details).await?;
            assert!(leak.is_overdue());
            assert_eq!(overdue().await?.len(), 1);

            assert!(close(&mut leak, None).await.is_err(), "assess first");
            assert!(
                complement(&mut leak, None).await.is_err(),
                "no partial notice"
            );
            assess(&mut leak, Risk::Relevant, Some("Rotated credentials")).await?;
            notify_anpd(
                &mut leak,
                Some("ANPD-123"),
                Some(at("2026-01-06T10:00:00Z")),
                true,
            )
            .await?;
            assert!(leak.is_complement_overdue());
            assert_eq!(complement_overdue().await?.len(), 1);
            complement(&mut leak, None).await?;
            assert!(complement_overdue().await?.is_empty());

            assert!(leak.is_pending(), "subjects not notified yet");
            notify_subjects(&mut leak, None).await?;
            assert!(overdue().await?.is_empty());
            close(&mut leak, None).await?;
            assert_eq!(leak.measures.as_deref(), Some("Rotated credentials"));

            let mut minor = open("Misdirected email", None, Details::default()).await?;
            assess(&mut minor, Risk::Low, None).await?;
            assert!(!minor.is_pending(), "low risk needs no notice");

            assert!(forget(leak).await.is_err(), "kept for 5 years");
            assert_eq!(Incident::query().count().await?, 2);
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
