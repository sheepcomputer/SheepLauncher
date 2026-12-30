pub(crate) mod pack;

use std::time::{Duration, Instant};
use time::OffsetDateTime;
use ureq::{Body, http::Response};

fn retry_delay(header: Option<&str>, retry: u32, now: OffsetDateTime) -> u64 {
    let fallback = 10 * (1 << retry);
    let Some(header) = header.map(str::trim) else {
        return fallback;
    };
    if let Ok(seconds) = header.parse::<u64>() {
        return if seconds > 0 { seconds } else { fallback };
    }
    let format = time::macros::format_description!(
        "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
    );
    time::PrimitiveDateTime::parse(header, format)
        .ok()
        .map(|date| date.assume_utc().unix_timestamp() - now.unix_timestamp())
        .filter(|seconds| *seconds > 0)
        .map_or(fallback, |seconds| seconds as u64)
}

pub(crate) fn send<E>(
    log: impl Fn(&str),
    remaining: impl Fn() -> Result<Duration, E>,
    mut send: impl FnMut(Duration) -> Result<Response<Body>, E>,
) -> Result<Response<Body>, E> {
    for retry in 0..=4 {
        let reply = send(remaining()?)?;
        if reply.status().as_u16() != 429 {
            return Ok(reply);
        }
        remaining()?;
        let header = reply
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok());
        let seconds = retry_delay(header, retry, OffsetDateTime::now_utc());
        if seconds > 60 || retry == 4 {
            log("Request Rate Limited for this request.");
            return Ok(reply);
        }
        drop(reply);
        log("Rate Limited! Waiting to retry.");
        let until = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < until {
            let wait = until.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining()?.min(wait).min(Duration::from_millis(100)));
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn reply(status: u16, header: &str) -> Result<Response<Body>, &'static str> {
        Ok(Response::builder()
            .status(status)
            .header("Retry-After", header)
            .body(Body::builder().data(b"private fixture response".to_vec()))
            .unwrap())
    }

    #[test]
    fn retry_after_uses_positive_seconds_or_utc_http_dates() {
        let now = time::macros::datetime!(2025-10-21 07:28:00 UTC);
        assert_eq!(
            retry_delay(Some(" Tue, 21 Oct 2025 07:28:30 GMT "), 0, now),
            30
        );
        assert_eq!(retry_delay(Some(" 5 "), 3, now), 5);
        for header in [
            None,
            Some("invalid"),
            Some("-1"),
            Some("0"),
            Some("Tue, 21 Oct 2025 07:27:30 GMT"),
        ] {
            assert_eq!(retry_delay(header, 0, now), 10);
            assert_eq!(retry_delay(header, 1, now), 20);
            assert_eq!(retry_delay(header, 2, now), 40);
            assert_eq!(retry_delay(header, 3, now), 80);
        }
    }

    #[test]
    fn retries_only_429_and_logs_fixed_text() {
        let lines = RefCell::new(Vec::new());
        let log = |text: &str| lines.borrow_mut().push(text.to_owned());
        let remaining = || Ok(Duration::MAX);
        let mut calls = 0;
        let response = send(log, remaining, |_| {
            calls += 1;
            reply(if calls == 1 { 429 } else { 200 }, "1")
        })
        .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(calls, 2);
        assert_eq!(
            send(log, remaining, |_| reply(503, "1"))
                .unwrap()
                .status()
                .as_u16(),
            503
        );
        assert_eq!(
            send(log, remaining, |_| reply(429, "61"))
                .unwrap()
                .status()
                .as_u16(),
            429
        );
        assert_eq!(
            *lines.borrow(),
            [
                "Rate Limited! Waiting to retry.",
                "Request Rate Limited for this request."
            ]
        );
    }

    #[test]
    fn cancelled_or_expired_waits_never_send_a_second_request() {
        let mut calls = 0;
        let checks = Cell::new(0);
        let remaining = || {
            checks.set(checks.get() + 1);
            if checks.get() <= 3 {
                Ok(Duration::MAX)
            } else {
                Err("Cancelled")
            }
        };
        let result = send(
            |_| {},
            remaining,
            |_| {
                calls += 1;
                reply(429, "30")
            },
        );
        assert!(matches!(result, Err("Cancelled")));
        assert_eq!(calls, 1);
        let deadline = Instant::now() + Duration::from_millis(30);
        let remaining = || {
            deadline
                .checked_duration_since(Instant::now())
                .ok_or("Timeout")
        };
        let result = send(
            |_| {},
            remaining,
            |_| {
                calls += 1;
                reply(429, "30")
            },
        );
        assert!(matches!(result, Err("Timeout")));
        assert_eq!(calls, 2);
    }
}
