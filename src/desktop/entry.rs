//! The forms that edit a finished entry (project, tag, start, end and duration)
//! and the start of the running timer.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Timelike};
use tagtime::{Action, Entry};
use uuid::Uuid;

const DATE: &str = "%d.%m.%Y";

pub struct EntryForm {
    pub id: Uuid,
    pub project: Uuid,
    pub tag: Option<Uuid>,
    start: Option<NaiveDateTime>,
    end: Option<NaiveDateTime>,
    pub start_date: String,
    pub start_time: String,
    pub end_date: String,
    pub end_time: String,
    pub duration: String,
}

/// Which text field the person changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Start,
    End,
    Duration,
}

impl EntryForm {
    pub fn new(entry: &Entry) -> Option<Self> {
        let local = |raw: &str| {
            DateTime::parse_from_rfc3339(raw)
                .ok()
                .map(|time| time.with_timezone(&Local).naive_local())
        };
        let start = local(&entry.started_at)?;
        let end = local(entry.stopped_at.as_deref()?)?;
        let mut form = Self {
            id: entry.id,
            project: entry.project_id,
            tag: entry.tag_id,
            start: Some(start),
            end: Some(end),
            start_date: start.format(DATE).to_string(),
            start_time: clock_text(start.time()),
            end_date: end.format(DATE).to_string(),
            end_time: clock_text(end.time()),
            duration: String::new(),
        };
        form.refresh_duration();
        Some(form)
    }

    pub fn start(&self) -> Option<NaiveDateTime> {
        self.start
    }

    pub fn end(&self) -> Option<NaiveDateTime> {
        self.end
    }

    /// Updates the other fields after `field` changed. A new duration moves the end.
    pub fn changed(&mut self, field: Field) {
        match field {
            Field::Start => {
                self.start = combine(&self.start_date, &self.start_time, self.start);
                self.refresh_duration();
            }
            Field::End => {
                self.end = combine(&self.end_date, &self.end_time, self.end);
                self.refresh_duration();
            }
            Field::Duration => {
                if let (Some(start), Some(length)) = (self.start, parse_duration(&self.duration)) {
                    let end = start + length;
                    self.end = Some(end);
                    self.end_date = end.format(DATE).to_string();
                    self.end_time = clock_text(end.time());
                }
            }
        }
    }

    fn refresh_duration(&mut self) {
        if let (Some(start), Some(end)) = (self.start, self.end)
            && end >= start
        {
            self.duration = duration_text(end - start);
        }
    }

    pub fn invalid(&self, field: Field) -> bool {
        match field {
            Field::Start => self.start.is_none(),
            Field::End => self.end.is_none(),
            Field::Duration => parse_duration(&self.duration).is_none(),
        }
    }

    /// Checks the form and builds the change for Supabase.
    pub fn action(&self, now: DateTime<Local>) -> Result<Action, &'static str> {
        let (Some(start), Some(end)) = (self.start, self.end) else {
            return Err("Проверьте формат: дата ДД.ММ.ГГГГ, время ЧЧ:ММ.");
        };
        if end < start {
            return Err("Конец записи раньше начала.");
        }
        let zone = |time: NaiveDateTime| {
            Local
                .from_local_datetime(&time)
                .earliest()
                .ok_or("Такого времени нет в вашем часовом поясе.")
        };
        let (start, end) = (zone(start)?, zone(end)?);
        if end > now + TimeDelta::minutes(1) {
            return Err("Конец записи не может быть в будущем.");
        }
        Ok(Action::UpdateEntry {
            id: self.id,
            project_id: self.project,
            tag_id: self.tag,
            started_at: start.to_rfc3339(),
            stopped_at: end.to_rfc3339(),
        })
    }
}

/// The start of the running timer: a date and a time.
pub struct StartForm {
    pub id: Uuid,
    start: Option<NaiveDateTime>,
    pub date: String,
    pub time: String,
    pub focus: bool,
}

impl StartForm {
    pub fn new(entry: &Entry) -> Option<Self> {
        if entry.stopped_at.is_some() {
            return None;
        }
        let start = DateTime::parse_from_rfc3339(&entry.started_at)
            .ok()?
            .with_timezone(&Local)
            .naive_local();
        Some(Self {
            id: entry.id,
            start: Some(start),
            date: start.format(DATE).to_string(),
            time: clock_text(start.time()),
            focus: true,
        })
    }

    pub fn changed(&mut self) {
        self.start = combine(&self.date, &self.time, self.start);
    }

    pub fn invalid(&self) -> bool {
        self.start.is_none()
    }

    /// The time the timer would show with this start.
    pub fn elapsed(&self, now: DateTime<Local>) -> Option<TimeDelta> {
        let start = Local.from_local_datetime(&self.start?).earliest()?;
        Some(now - start)
    }

    pub fn action(&self, now: DateTime<Local>) -> Result<Action, &'static str> {
        let start = self
            .start
            .ok_or("Проверьте формат: дата ДД.ММ.ГГГГ, время ЧЧ:ММ.")?;
        let start = Local
            .from_local_datetime(&start)
            .earliest()
            .ok_or("Такого времени нет в вашем часовом поясе.")?;
        if start > now + TimeDelta::minutes(1) {
            return Err("Начало таймера не может быть в будущем.");
        }
        Ok(Action::SetActiveStart {
            id: self.id,
            started_at: start.to_rfc3339(),
        })
    }
}

/// Formats a length as `H:MM:SS`.
pub fn length_text(length: TimeDelta) -> String {
    duration_text(length)
}

/// Reads a date and a time, keeping the previous seconds while the minutes stay the same.
fn combine(date: &str, time: &str, previous: Option<NaiveDateTime>) -> Option<NaiveDateTime> {
    let date = NaiveDate::parse_from_str(date.trim(), DATE).ok()?;
    let mut time = parse_clock(time)?;
    if let Some(previous) = previous.map(|previous| previous.time())
        && time.second() == 0
        && (previous.hour(), previous.minute()) == (time.hour(), time.minute())
    {
        time = previous;
    }
    Some(date.and_time(time))
}

fn parse_clock(text: &str) -> Option<NaiveTime> {
    let text = text.trim();
    NaiveTime::parse_from_str(text, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(text, "%H:%M"))
        .ok()
}

fn clock_text(time: NaiveTime) -> String {
    time.format("%H:%M").to_string()
}

/// Reads `H:MM` or `H:MM:SS`, where hours may exceed 24.
pub fn parse_duration(text: &str) -> Option<TimeDelta> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|part| part.is_empty()) {
        return None;
    }
    let number = |part: &str| {
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse::<i64>().ok())
            .flatten()
    };
    let hours = number(parts[0]).filter(|hours| *hours <= 9999)?;
    let minutes = number(parts[1]).filter(|minutes| *minutes < 60)?;
    let seconds = match parts.get(2) {
        Some(part) => number(part).filter(|seconds| *seconds < 60)?,
        None => 0,
    };
    Some(TimeDelta::seconds(hours * 3600 + minutes * 60 + seconds))
}

fn duration_text(length: TimeDelta) -> String {
    let seconds = length.num_seconds().max(0);
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> EntryForm {
        let at = |hour, minute, second| {
            Local
                .with_ymd_and_hms(2026, 12, 3, hour, minute, second)
                .unwrap()
                .to_rfc3339()
        };
        EntryForm::new(&Entry {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            tag_id: None,
            started_at: at(11, 5, 30),
            stopped_at: Some(at(12, 40, 30)),
        })
        .unwrap()
    }

    fn later() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 4, 0, 0, 0).unwrap()
    }

    #[test]
    fn shows_the_entry_in_local_fields() {
        let form = form();
        assert_eq!(form.start_date, "03.12.2026");
        assert_eq!(form.start_time, "11:05");
        assert_eq!(form.end_time, "12:40");
        assert_eq!(form.duration, "1:35:00");
    }

    #[test]
    fn duration_moves_the_end() {
        let mut form = form();
        form.duration = "2:00".into();
        form.changed(Field::Duration);
        assert_eq!(form.end_time, "13:05");
        assert_eq!(form.end().unwrap().time().second(), 30);
        form.duration = "14:00:00".into();
        form.changed(Field::Duration);
        assert_eq!(
            (form.end_date.as_str(), form.end_time.as_str()),
            ("04.12.2026", "01:05")
        );
    }

    #[test]
    fn start_and_end_update_the_duration() {
        let mut form = form();
        form.start_time = "10:35".into();
        form.changed(Field::Start);
        assert_eq!(form.duration, "2:05:30");
        form.end_time = "12:40".into();
        form.changed(Field::End);
        assert_eq!(
            form.duration, "2:05:30",
            "unchanged minutes keep the seconds"
        );
        form.end_time = "12:50".into();
        form.changed(Field::End);
        assert_eq!(form.duration, "2:15:00");
    }

    #[test]
    fn rejects_invalid_or_reversed_times() {
        let mut form = form();
        form.start_date = "32.12.2026".into();
        form.changed(Field::Start);
        assert!(form.invalid(Field::Start));
        assert!(form.action(later()).is_err());

        let mut form = self::form();
        form.end_time = "10:00".into();
        form.changed(Field::End);
        assert_eq!(
            form.action(later()).err(),
            Some("Конец записи раньше начала.")
        );

        let form = self::form();
        let early = Local.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap();
        assert!(form.action(early).is_err());
        assert!(matches!(
            form.action(later()),
            Ok(Action::UpdateEntry { .. })
        ));
    }

    #[test]
    fn moves_the_start_of_the_running_timer() {
        let started = Local.with_ymd_and_hms(2026, 12, 3, 11, 5, 30).unwrap();
        let running = Entry {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            tag_id: None,
            started_at: started.to_rfc3339(),
            stopped_at: None,
        };
        let mut form = StartForm::new(&running).unwrap();
        assert_eq!(
            (form.date.as_str(), form.time.as_str()),
            ("03.12.2026", "11:05")
        );
        let now = Local.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap();
        form.time = "10:30".into();
        form.changed();
        assert_eq!(form.elapsed(now), Some(TimeDelta::minutes(90)));
        assert!(matches!(
            form.action(now),
            Ok(Action::SetActiveStart { .. })
        ));

        form.time = "12:30".into();
        form.changed();
        assert_eq!(
            form.action(now).err(),
            Some("Начало таймера не может быть в будущем.")
        );
        form.time = "25:00".into();
        form.changed();
        assert!(form.invalid());

        let finished = Entry {
            stopped_at: Some(now.to_rfc3339()),
            ..running
        };
        assert!(StartForm::new(&finished).is_none());
    }

    #[test]
    fn reads_durations() {
        assert_eq!(parse_duration("1:35"), Some(TimeDelta::minutes(95)));
        assert_eq!(
            parse_duration(" 26:00:05 "),
            Some(TimeDelta::seconds(93_605))
        );
        for text in ["", "90", "1:60", "1:5:", "-1:00", "1:00:60", "a:00"] {
            assert_eq!(parse_duration(text), None, "{text}");
        }
    }
}
