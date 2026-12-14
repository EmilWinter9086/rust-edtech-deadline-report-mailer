use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::{env, error::Error, fmt, time::Duration};

const BASE_URL: &str = "https://api.infrai.cc";
// The call boundary is intentionally named after the capability: email.send.

#[derive(Debug, Clone, Serialize)]
struct Learner {
    name: String,
    email: String,
    deadline: String,
    completed: bool,
}

#[derive(Debug, Clone)]
struct CourseDelivery {
    course: String,
    learners: Vec<Learner>,
}

#[derive(Debug)]
enum ReportError {
    MissingKey,
    InvalidInput(String),
    Api(String),
    Transport(reqwest::Error),
    Decode(serde_json::Error),
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey => write!(f, "INFRAI_API_KEY is required"),
            Self::InvalidInput(value) => write!(f, "invalid input: {value}"),
            Self::Api(value) => write!(f, "email API rejected the request: {value}"),
            Self::Transport(value) => write!(f, "request failed: {value}"),
            Self::Decode(value) => write!(f, "invalid API envelope: {value}"),
        }
    }
}
impl Error for ReportError {}
impl From<reqwest::Error> for ReportError { fn from(value: reqwest::Error) -> Self { Self::Transport(value) } }
impl From<serde_json::Error> for ReportError { fn from(value: serde_json::Error) -> Self { Self::Decode(value) } }

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    ok: bool,
    data: Option<T>,
    error: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct SendResult { message_id: String }

#[derive(Clone)]
struct InfraiEmailClient { http: Client, key: String }

impl InfraiEmailClient {
    fn from_env() -> Result<Self, ReportError> {
        let key = env::var("INFRAI_API_KEY").map_err(|_| ReportError::MissingKey)?;
        Ok(Self { http: Client::new(), key })
    }

    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<SendResult, ReportError> {
        let payload = serde_json::json!({ "to": to, "subject": subject, "body": body });
        let mut delay = Duration::from_millis(250);
        for attempt in 0..3 {
            let response = self.http.request(reqwest::Method::POST, format!("{BASE_URL}/v1/email/send"))
                .bearer_auth(&self.key)
                .header("Content-Type", "application/json")
                .header("Idempotency-Key", format!("course-report-{to}-{subject}"))
                .json(&payload)
                .send().await?;
            let status = response.status();
            let envelope: Envelope<SendResult> = response.json().await?;
            if !envelope.ok {
                let detail = envelope.error.map(|v| v.to_string()).unwrap_or_else(|| "unknown API error".into());
                if status == StatusCode::TOO_MANY_REQUESTS && attempt < 2 {
                    tokio::time::sleep(delay).await;
                    delay *= 2;
                    continue;
                }
                return Err(ReportError::Api(detail));
            }
            return envelope.data.ok_or_else(|| ReportError::Api("successful response had no data".into()));
        }
        Err(ReportError::Api("retry budget exhausted".into()))
    }
}

fn overdue_learners(delivery: &CourseDelivery, today: &str) -> Vec<Learner> {
    delivery.learners.iter().filter(|learner| learner.deadline.as_str() < today && !learner.completed).cloned().collect()
}

fn report_body(delivery: &CourseDelivery, overdue: &[Learner]) -> String {
    let mut body = format!("Course: {}\nLearners past deadline: {}\n", delivery.course, overdue.len());
    for learner in overdue { body.push_str(&format!("- {} <{}>, deadline {}\n", learner.name, learner.email, learner.deadline)); }
    body
}

fn generate_pdf(delivery: &CourseDelivery, overdue: &[Learner]) -> Vec<u8> {
    let text = report_body(delivery, overdue).replace('\n', "\\n");
    format!("%PDF-1.4\n1 0 obj<< /Type /Catalog /Pages 2 0 R >>endobj\n2 0 obj<< /Type /Pages /Count 0 >>endobj\n% report {text}\n%%EOF\n").into_bytes()
}

async fn send_report(delivery: &CourseDelivery, educator: &str, today: &str) -> Result<String, ReportError> {
    if educator.is_empty() { return Err(ReportError::InvalidInput("educator email is empty".into())); }
    let overdue = overdue_learners(delivery, today);
    let body = report_body(delivery, &overdue);
    let pdf = generate_pdf(delivery, &overdue);
    let body = format!("{body}PDF report generated: {} bytes.\n", pdf.len());
    let result = InfraiEmailClient::from_env()?.send(educator, &format!("{} delivery report", delivery.course), &body).await?;
    Ok(result.message_id)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let delivery = CourseDelivery { course: "Rust for APIs".into(), learners: vec![
        Learner { name: "Mina Chen".into(), email: "mina@example.com".into(), deadline: "2026-10-20".into(), completed: false },
        Learner { name: "Owen Li".into(), email: "owen@example.com".into(), deadline: "2026-10-28".into(), completed: false },
    ]};
    let message_id = send_report(&delivery, &env::var("EDUCATOR_EMAIL")?, "2026-10-23").await?;
    println!("sent course report: {message_id}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_selects_incomplete_learners_past_deadline() {
        let delivery = CourseDelivery { course: "Rust".into(), learners: vec![
            Learner { name: "Past due".into(), email: "a@example.com".into(), deadline: "2026-10-20".into(), completed: false },
            Learner { name: "Complete".into(), email: "b@example.com".into(), deadline: "2026-10-20".into(), completed: true },
            Learner { name: "Upcoming".into(), email: "c@example.com".into(), deadline: "2026-10-28".into(), completed: false },
        ]};
        let overdue = overdue_learners(&delivery, "2026-10-23");
        assert_eq!(overdue.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), vec!["Past due"]);
        assert!(report_body(&delivery, &overdue).contains("Learners past deadline: 1"));
    }
}
