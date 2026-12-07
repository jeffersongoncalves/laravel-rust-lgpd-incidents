![Laravel Rust LGPD Incidents](banners/laravel-rust-lgpd-incidents.png)

# Laravel Rust LGPD Incidents

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-lgpd-incidents?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-lgpd-incidents/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-lgpd-incidents/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-lgpd-incidents/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-lgpd-incidents?style=flat-square)](LICENSE.md)

LGPD security incidents (art. 48, Res. CD/ANPD 15/2024) for [Laravel for Rust](https://laravel.com/rust): register an incident, assess its risk, notify the ANPD and the data subjects within 3 business days of its discovery (weekends and Brazilian national holidays skipped, via [laravel-rust-brazil-holidays](https://github.com/jeffersongoncalves/laravel-rust-brazil-holidays)), complement a partial ANPD notice within 20 business days, list what's overdue and keep the records for 5 years.

Rust port of [jeffersongoncalves/laravel-lgpd-incidents](https://github.com/jeffersongoncalves/laravel-lgpd-incidents).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.
>
> This crate gives you tooling. It does not make you compliant on its own.

## Installation

```toml
[dependencies]
laravel-rust-lgpd-incidents = { git = "https://github.com/jeffersongoncalves/laravel-rust-lgpd-incidents" }
```

```rust
providers.add(laravel_rust_lgpd_incidents::LgpdIncidentsServiceProvider); // migration + lgpd:incidents-overdue
```

State and municipal holidays: register `BrazilHolidaysServiceProvider` and add them to its config; this crate uses it when present.

| Env | Default | |
|---|---|---|
| `LGPD_INCIDENTS_DEADLINE_BUSINESS_DAYS` | `3` | ANPD and data subject notice (art. 6) |
| `LGPD_INCIDENTS_COMPLEMENT_BUSINESS_DAYS` | `20` | Complement of a partial ANPD notice (art. 6, § 3) |
| `LGPD_INCIDENTS_KEEP_YEARS` | `5` | Records can't be deleted before (art. 10) |

## Usage

```rust
use laravel_rust_lgpd_incidents::{self as incidents, Details, Risk};

let mut leak = incidents::open("Leaked backup", None, Details {
    data_categories: Some(vec!["email".into(), "password".into()]),
    affected_subjects: Some(1200),
    ..Details::default()
}).await?;                                                   // due_at = end of the 3rd business day

incidents::assess(&mut leak, Risk::Relevant, Some("Rotated credentials")).await?;
incidents::notify_anpd(&mut leak, Some("ANPD-123"), None, true).await?;   // partial: complement due in 20 business days
incidents::complement(&mut leak, None).await?;
incidents::notify_subjects(&mut leak, None).await?;
incidents::close(&mut leak, None).await?;

incidents::overdue().await?;             // pending notices past due_at
incidents::complement_overdue().await?;  // partial notices not complemented in time
incidents::forget(old).await?;           // only once older than 5 years
```

An incident assessed as `Risk::Low` needs no notice. Deadlines end at 23:59:59 Brasília time (fixed -03:00).

```bash
your-app lgpd:incidents-overdue
```

## Errors

Every function returns `laravel::Result`: closing an incident whose risk wasn't assessed, complementing without a partial notice and deleting a record younger than `keep_years` are errors. Differences from the PHP package: no events (`IncidentOpened`, `IncidentOverdue`...); read `overdue()` / `complement_overdue()` or schedule the command.

## Testing

```bash
cargo test
```

On Windows, run the database tests in Docker (`rust:1`); SQLite paths on `D:\` trip the test database.

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
