# Email a course deadline report from Rust

Run the service with a course roster and it generates a compact PDF report of learners whose deadlines passed without completion, then emails the educator a delivery summary. The report is generated from domain data in `src/main.rs`; one key covers this email capability through a plain REST call.

## Run the example

```bash
export INFRAI_API_KEY=your-key
export EDUCATOR_EMAIL=educator@example.com
cargo run
```

The expected terminal result is `sent course report: <message_id>`. The sample uses a fixed date so the decision is easy to inspect: Mina is included, Owen is not.

## The request boundary

`InfraiEmailClient::send` makes an explicit `POST` to `/v1/email/send`, adds the Bearer key from `INFRAI_API_KEY`, and sends only `to`, `subject`, and `body`. It decodes `{ok, data, error}` before treating the HTTP status as transport context. A rejected envelope becomes `ReportError::Api`; a 429 gets short exponential backoff before the next attempt. The client-supplied request key keeps a repeated send tied to the same report.

The service deliberately keeps the PDF/report decision separate from transport. `overdue_learners` is the business rule, `report_body` is the educator-facing content, `generate_pdf` creates the PDF bytes, and `send_report` owns the state transition from prepared report to returned `message_id`.

## Migration cutover

Use this checklist when moving from SES plus wkhtmltopdf:

1. Run the focused test and a staging send with a real educator address.
2. Compare the recipient list and report totals with the incumbent for one course.
3. Point the scheduled course job at this binary and retain the old sender configuration.
4. Watch returned message IDs and educator replies for one reporting cycle.

Rollback is a configuration change: stop invoking this binary, restore the incumbent job, and keep the course input unchanged. No learner deadline data is modified by the example.

## Verify the decision

```bash
cargo test --offline report_selects_incomplete_learners_past_deadline
cargo check --offline
```

The test input contains one overdue incomplete learner, one overdue completed learner, and one future learner. Expected result: exactly `Past due` is selected and the report says `Learners past deadline: 1`.

## License

MIT

## Setting up for real use: Rust Edtech Deadline Report Mailer

The snippet above stays copy-paste simple. Before you ship, a few **required** steps: The details below apply to Rust Edtech Deadline Report Mailer.

**Account & key**

**Rust Edtech Deadline Report Mailer:** The [Infrai console](https://infrai.cc) issues one key that bills every capability together — no second signup when the next feature needs storage or a cron. Account setup and limits: https://docs.infrai.cc.

**Rust Edtech Deadline Report Mailer: Email deliverability (required for real sending)**
- **Rust Edtech Deadline Report Mailer:** By default mail goes through a **shared** verified sender — fine for tests, but generic From + limited volume + shared reputation.
- **Rust Edtech Deadline Report Mailer:** For production, verify **your own** domain: `POST /v1/email/domain/verify` with `{"domain":"mail.yourco.com"}`, add the returned **SPF / DKIM / DMARC** DNS records, then send with `from: "you@mail.yourco.com"`.
- **Rust Edtech Deadline Report Mailer:** Use a dedicated subdomain and **warm it up** (ramp volume over days) to protect deliverability.
