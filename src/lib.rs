//! LGPD security incidents (art. 48, Res. CD/ANPD 15/2024) for Laravel for Rust: register an
//! incident, assess its risk, notify the ANPD and the data subjects within 3 business days of its
//! discovery (Brazilian holidays skipped), complement a partial ANPD notice within 20 business
//! days, list what's overdue (`lgpd:incidents-overdue`) and keep the records for 5 years.

use laravel::config::{Config, Env};
use laravel::console::clap;
use laravel::container::Registrar;
use laravel::db::{self, Json, col};
use laravel::foundation::ServiceProvider;
use laravel::model::{create, model, update};
use laravel::time::tz::{self, TimeZone};
use laravel::time::{Timestamp, ToSpan};
use laravel_rust_brazil_holidays::{BrazilHolidays, BrazilHolidaysConfig};
use serde_json::Value;

/// Res. CD/ANPD 15/2024, art. 5: communicate an incident that may cause relevant risk or damage
/// to the data subjects (sensitive data, children, financial or authentication data, large scale).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Low,
    Relevant,
}

impl Risk {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Relevant => "relevant",
        }
    }
}

#[model(table = "lgpd_incidents")]
pub struct Incident {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub occurred_at: Option<Timestamp>,
    pub discovered_at: Timestamp,
    pub due_at: Timestamp,
    /// `low`, `relevant`, or `None` while under assessment.
    pub risk: Option<String>,
    pub data_categories: Option<Json<Value>>,
    pub affected_subjects: Option<i64>,
    pub measures: Option<String>,
    pub anpd_notified_at: Option<Timestamp>,
    pub anpd_protocol: Option<String>,
    pub subjects_notified_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub complement_due_at: Option<Timestamp>,
    pub complemented_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Incident {
    /// Open, not assessed as low risk, and the ANPD or the data subjects not notified yet.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.closed_at.is_none()
            && self.risk.as_deref() != Some(Risk::Low.as_str())
            && (self.anpd_notified_at.is_none() || self.subjects_notified_at.is_none())
    }

    #[must_use]
    pub fn is_overdue(&self) -> bool {
        self.is_pending() && self.due_at < Timestamp::now()
    }

    #[must_use]
    pub fn owes_complement(&self) -> bool {
        self.complement_due_at.is_some() && self.complemented_at.is_none()
    }

    #[must_use]
    pub fn is_complement_overdue(&self) -> bool {
        self.owes_complement()
            && self
                .complement_due_at
                .is_some_and(|due| due < Timestamp::now())
    }
}

/// Optional details of a new incident.
#[derive(Debug, Clone, Default)]
pub struct Details {
    pub description: Option<String>,
    pub occurred_at: Option<Timestamp>,
    pub data_categories: Option<Vec<String>>,
    pub affected_subjects: Option<i64>,
}

/// Package config, from `LGPD_INCIDENTS_*`.
#[derive(Debug, Clone)]
pub struct IncidentsConfig {
    /// `LGPD_INCIDENTS_DEADLINE_BUSINESS_DAYS`, default 3 (art. 6).
    pub deadline_business_days: i32,
    /// `LGPD_INCIDENTS_COMPLEMENT_BUSINESS_DAYS`, default 20 (art. 6, § 3).
    pub complement_business_days: i32,
    /// `LGPD_INCIDENTS_KEEP_YEARS`, default 5 (art. 10): younger records can't be deleted.
    pub keep_years: i64,
}

fn config() -> IncidentsConfig {
    laravel::config::config()
        .section::<IncidentsConfig>()
        .clone()
}

// ponytail: Brasília time, fixed -03:00 (no DST since 2019); other Brazilian zones end the day 1-2h off.
fn brasilia() -> TimeZone {
    TimeZone::fixed(tz::offset(-3))
}

fn holidays() -> BrazilHolidays {
    let config = laravel::config::config()
        .get::<BrazilHolidaysConfig>()
        .cloned()
        .unwrap_or_default();
    BrazilHolidays::new(config)
}

/// End of the day `days` business days after `from` (Brasília time).
///
/// # Errors
///
/// On a date out of range.
pub fn business_deadline(from: Timestamp, days: i32) -> laravel::Result<Timestamp> {
    let day = holidays().add_business_days(from.to_zoned_datetime(brasilia()).date(), days);
    Ok(day
        .to_zoned_datetime(brasilia())?
        .checked_add(1.day())?
        .checked_sub(1.nanosecond())?
        .timestamp())
}

/// The ANPD deadline of an incident discovered at `discovered_at`.
///
/// # Errors
///
/// On a date out of range.
pub fn deadline(discovered_at: Timestamp) -> laravel::Result<Timestamp> {
    business_deadline(discovered_at, config().deadline_business_days)
}

/// Register an incident, `discovered_at` defaulting to now.
///
/// # Errors
///
/// When the insert fails.
pub async fn open(
    title: &str,
    discovered_at: Option<Timestamp>,
    details: Details,
) -> laravel::Result<Incident> {
    let discovered_at = discovered_at.unwrap_or_else(Timestamp::now);
    create!(Incident {
        title: title,
        description: details.description,
        occurred_at: details.occurred_at,
        discovered_at,
        due_at: deadline(discovered_at)?,
        risk: None::<String>,
        data_categories: details.data_categories.map(|c| Json(Value::from(c))),
        affected_subjects: details.affected_subjects,
        measures: None::<String>,
        anpd_notified_at: None::<Timestamp>,
        anpd_protocol: None::<String>,
        subjects_notified_at: None::<Timestamp>,
        closed_at: None::<Timestamp>,
        complement_due_at: None::<Timestamp>,
        complemented_at: None::<Timestamp>,
    })
    .await
}

/// Record the risk assessment (and the measures taken, when given).
///
/// # Errors
///
/// When the update fails.
pub async fn assess(
    incident: &mut Incident,
    risk: Risk,
    measures: Option<&str>,
) -> laravel::Result<()> {
    let measures = measures
        .map(str::to_owned)
        .or_else(|| incident.measures.clone());
    update!(incident {
        risk: Some(risk.as_str().to_owned()),
        measures
    })
    .await
}

/// The ANPD was notified. A `partial` notice must be complemented within 20 business days.
///
/// # Errors
///
/// When the update fails.
pub async fn notify_anpd(
    incident: &mut Incident,
    protocol: Option<&str>,
    at: Option<Timestamp>,
    partial: bool,
) -> laravel::Result<()> {
    let at = at.unwrap_or_else(Timestamp::now);
    let complement_due_at = if partial {
        Some(business_deadline(at, config().complement_business_days)?)
    } else {
        None
    };
    update!(incident {
        anpd_notified_at: Some(at),
        anpd_protocol: protocol.map(str::to_owned),
        complement_due_at,
        complemented_at: None,
    })
    .await
}

/// The partial ANPD notice was complemented.
///
/// # Errors
///
/// When there is no partial notice, or the update fails.
pub async fn complement(incident: &mut Incident, at: Option<Timestamp>) -> laravel::Result<()> {
    if incident.complement_due_at.is_none() {
        return Err(laravel::Error::msg(format!(
            "Incident [{}] has no partial ANPD notice to complement.",
            incident.id
        )));
    }
    update!(incident {
        complemented_at: Some(at.unwrap_or_else(Timestamp::now))
    })
    .await
}

/// The data subjects were notified.
///
/// # Errors
///
/// When the update fails.
pub async fn notify_subjects(
    incident: &mut Incident,
    at: Option<Timestamp>,
) -> laravel::Result<()> {
    update!(incident {
        subjects_notified_at: Some(at.unwrap_or_else(Timestamp::now))
    })
    .await
}

/// Close the incident.
///
/// # Errors
///
/// When the risk wasn't assessed, or the update fails.
pub async fn close(incident: &mut Incident, measures: Option<&str>) -> laravel::Result<()> {
    if incident.risk.is_none() {
        return Err(laravel::Error::msg(format!(
            "Assess the risk of incident [{}] before closing it.",
            incident.id
        )));
    }
    let measures = measures
        .map(str::to_owned)
        .or_else(|| incident.measures.clone());
    update!(incident {
        closed_at: Some(Timestamp::now()),
        measures
    })
    .await
}

/// Delete an incident record, only once it is older than `keep_years`.
///
/// # Errors
///
/// When the record is younger than `keep_years`, or the delete fails.
pub async fn forget(incident: Incident) -> laravel::Result<()> {
    let years = config().keep_years;
    let limit = Timestamp::now()
        .to_zoned_datetime(TimeZone::UTC)
        .checked_sub(years.years())?
        .timestamp();
    if incident.created_at > limit {
        return Err(laravel::Error::msg(format!(
            "Incident records must be kept for {years} years (Res. CD/ANPD 15/2024, art. 10)."
        )));
    }
    incident.delete().await
}

/// Pending incidents past their deadline, oldest first.
///
/// # Errors
///
/// When the query fails.
pub async fn overdue() -> laravel::Result<Vec<Incident>> {
    let pending = col("closed_at").is_null()
        & db::any([col("risk").is_null(), col("risk").ne(Risk::Low.as_str())])
        & db::any([
            col("anpd_notified_at").is_null(),
            col("subjects_notified_at").is_null(),
        ]);
    Incident::query()
        .filter(pending & Incident::due_at.lt(Timestamp::now()))
        .order_by(Incident::due_at.asc())
        .get()
        .await
}

/// Partial ANPD notices past their complement deadline.
///
/// # Errors
///
/// When the query fails.
pub async fn complement_overdue() -> laravel::Result<Vec<Incident>> {
    Incident::query()
        .filter(col("complemented_at").is_null() & col("complement_due_at").lt(Timestamp::now()))
        .order_by(Incident::id.asc())
        .get()
        .await
}

/// `lgpd:incidents-overdue`.
#[derive(clap::Parser)]
#[command(
    name = "lgpd:incidents-overdue",
    about = "List overdue LGPD incident notices"
)]
pub struct OverdueCommand;

#[laravel::console::command]
impl OverdueCommand {
    async fn handle(self) -> laravel::Result<()> {
        let incidents = overdue().await?;
        for incident in &incidents {
            println!(
                "#{} {}: due {}",
                incident.id, incident.title, incident.due_at
            );
        }
        println!("{} overdue incident(s).", incidents.len());
        let complements = complement_overdue().await?;
        for incident in &complements {
            let due = incident
                .complement_due_at
                .map(|at| at.to_string())
                .unwrap_or_default();
            println!(
                "#{} {}: ANPD complement due {due}",
                incident.id, incident.title
            );
        }
        println!("{} overdue ANPD complement(s).", complements.len());
        Ok(())
    }
}

/// Registers the `lgpd_incidents` migration and `lgpd:incidents-overdue`.
pub struct LgpdIncidentsServiceProvider;

impl ServiceProvider for LgpdIncidentsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(IncidentsConfig {
            deadline_business_days: env
                .get("LGPD_INCIDENTS_DEADLINE_BUSINESS_DAYS")
                .unwrap_or(3),
            complement_business_days: env
                .get("LGPD_INCIDENTS_COMPLEMENT_BUSINESS_DAYS")
                .unwrap_or(20),
            keep_years: env.get("LGPD_INCIDENTS_KEEP_YEARS").unwrap_or(5),
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.commands().add::<OverdueCommand>();
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");
