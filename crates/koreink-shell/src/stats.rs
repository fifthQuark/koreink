// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading stats (docs/10, `Stats.png`; version 2 in docs/20): Last 7 days, 4 weeks or This
//! year, with time read, books finished and days read, one bar chart, and the books read most.
//! Times come from `reading.db` (`koreink-library`'s `ReadingLog`): this device's sittings and,
//! with CrossPoint Sync, the other devices' from the account's history (D91). Bars follow the
//! device's own days, in its time zone.

use gtk4::glib;
use gtk4::prelude::*;
use koreink_library::{ReadingLog, Summary};
use koreink_text::{Text, tr};

use crate::ui::Ui;

/// The three choices at the top of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    /// Seven bars, one a day, today last.
    #[default]
    Week,
    /// Four bars of seven days each, the last ending today.
    Month,
    /// Twelve bars, one a month, January to December of this year.
    Year,
}

impl Period {
    /// All three, in the order shown.
    pub const ALL: [Period; 3] = [Period::Week, Period::Month, Period::Year];

    /// Its place in [`Period::ALL`].
    pub fn index(self) -> usize {
        Period::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// Its name on the page.
    pub fn name(self, t: &Text) -> String {
        match self {
            Period::Week => tr!(t, "shell-stats-week"),
            Period::Month => tr!(t, "shell-stats-month"),
            Period::Year => tr!(t, "shell-stats-year"),
        }
    }
}

/// The bars of one period: when each starts and ends, its label, the days it covers up to today,
/// and which bar holds today.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Start and end of each bar, in seconds since 1970, the end left out.
    pub bars: Vec<(i64, i64)>,
    /// The label under each bar.
    pub labels: Vec<String>,
    /// Each day of the period up to today, for "Days read".
    pub days: Vec<(i64, i64)>,
    /// The bar that holds today.
    pub current: usize,
}

/// One period, worked out from the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeriodStats {
    /// Its bars.
    pub plan: Plan,
    /// What was read in it.
    pub summary: Summary,
}

/// Midnight at the start of the day `d` is in, in the device's time zone.
fn midnight(d: &glib::DateTime) -> Option<glib::DateTime> {
    glib::DateTime::from_local(d.year(), d.month(), d.day_of_month(), 0, 0, 0.0).ok()
}

/// The bars of `period` as of `now`, in the device's time zone.
pub fn plan(period: Period, now: &glib::DateTime) -> Option<Plan> {
    let today = midnight(now)?;
    let day = |k: i32| -> Option<(i64, i64)> {
        let start = today.add_days(k).ok()?;
        let end = today.add_days(k + 1).ok()?;
        Some((start.to_unix(), end.to_unix()))
    };
    let label = |k: i32, format: &str| -> String {
        today
            .add_days(k)
            .ok()
            .and_then(|d| d.format(format).ok())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let mut p = Plan::default();
    match period {
        Period::Week => {
            for k in -6..=0 {
                p.bars.push(day(k)?);
                p.labels.push(label(k, "%a"));
                p.days.push(day(k)?);
            }
            p.current = 6;
        }
        Period::Month => {
            for w in 0..4 {
                let first = -27 + w * 7;
                let (start, _) = day(first)?;
                let (_, end) = day(first + 6)?;
                p.bars.push((start, end));
                p.labels.push(label(first, "%-d %b"));
            }
            for k in -27..=0 {
                p.days.push(day(k)?);
            }
            p.current = 3;
        }
        Period::Year => {
            let year = today.year();
            for m in 1..=12 {
                let start = glib::DateTime::from_local(year, m, 1, 0, 0, 0.0).ok()?;
                let end = start.add_months(1).ok()?;
                p.bars.push((start.to_unix(), end.to_unix()));
                p.labels.push(start.format("%b").ok()?.to_string());
            }
            let first = glib::DateTime::from_local(year, 1, 1, 0, 0, 0.0).ok()?;
            let mut d = first;
            while d.to_unix() <= today.to_unix() {
                let next = d.add_days(1).ok()?;
                p.days.push((d.to_unix(), next.to_unix()));
                d = next;
            }
            p.current = usize::try_from(today.month() - 1).unwrap_or(0);
        }
    }
    Some(p)
}

/// The three periods as of now, from `log`.
pub fn read(log: &ReadingLog) -> Vec<PeriodStats> {
    let now = crate::timezone::now().ok();
    Period::ALL
        .iter()
        .map(|period| {
            let plan = now
                .as_ref()
                .and_then(|n| plan(*period, n))
                .unwrap_or_default();
            let summary = log.summary(&plan.bars, &plan.days).unwrap_or_default();
            PeriodStats { plan, summary }
        })
        .collect()
}

/// Time read in the last 7 days, for the row in Settings.
pub fn last_week_seconds() -> Option<i64> {
    let log = ReadingLog::open_default().ok()?;
    let now = crate::timezone::now().ok()?;
    let p = plan(Period::Week, &now)?;
    log.summary(&p.bars, &p.days).ok().map(|s| s.seconds)
}

/// A time as people read it: "40 min", "2 h" or "5 h 40 min", in whole minutes.
pub fn duration(t: &Text, seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match (hours, minutes) {
        (0, m) => tr!(t, "shell-stats-minutes", minutes = m),
        (h, 0) => tr!(t, "shell-stats-hours", hours = h),
        (h, m) => tr!(t, "shell-stats-hours-minutes", hours = h, minutes = m),
    }
}

/// A book in the list under the chart.
#[derive(Debug, Clone)]
pub struct BookLine {
    /// Title.
    pub title: String,
    /// Authors.
    pub author: String,
    /// Its own cover, if it has one.
    pub cover: Option<std::path::PathBuf>,
    /// Seconds read in the period.
    pub seconds: i64,
    /// Its status is Finished.
    pub finished: bool,
}

/// What a tap does on the page.
pub struct Actions {
    /// A period was chosen.
    pub period: Box<dyn Fn(Period)>,
    /// A bar was tapped, by its place.
    pub bar: Box<dyn Fn(usize)>,
    /// A book was tapped, by its place in the list given.
    pub book: Box<dyn Fn(usize)>,
}

impl std::fmt::Debug for Actions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Actions")
    }
}

fn hbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Horizontal, spacing)
}

fn vbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Vertical, spacing)
}

fn text(s: &str, classes: &[&str]) -> gtk4::Label {
    let l = gtk4::Label::new(Some(s));
    for c in classes {
        l.add_css_class(c);
    }
    l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    l
}

/// The page under its title row, into `page`, `width` by `height` pixels. `books` are the
/// books read most, in order, as many as there is room for are shown.
#[expect(
    clippy::too_many_arguments,
    reason = "one page, laid out from its parts"
)]
pub fn page(
    ui: &Ui,
    t: &Text,
    page: &gtk4::Box,
    period: Period,
    shown: &PeriodStats,
    bar: Option<usize>,
    books: &[BookLine],
    width: i32,
    height: i32,
    actions: Actions,
) {
    let actions = std::rc::Rc::new(actions);
    let gap = ui.tokens.gap as i32;
    // Last 7 days, 4 weeks, This year.
    let names: Vec<String> = Period::ALL.iter().map(|p| p.name(t)).collect();
    let seg = ui.segments(&names, period.index());
    let mut c = seg.first_child();
    let mut i = 0;
    while let Some(w) = c {
        c = w.next_sibling();
        if let (Ok(b), Some(p)) = (w.downcast::<gtk4::Button>(), Period::ALL.get(i).copied()) {
            let a = std::rc::Rc::clone(&actions);
            b.connect_clicked(move |_| (a.period)(p));
        }
        i += 1;
    }
    page.append(&seg);

    // Three numbers.
    let s = &shown.summary;
    let numbers = hbox(0);
    numbers.add_css_class("ki-group");
    numbers.set_overflow(gtk4::Overflow::Hidden);
    numbers.add_css_class("ki-stats-numbers");
    for (value, name) in [
        (duration(t, s.seconds), tr!(t, "shell-stats-time-read")),
        (s.finished.to_string(), tr!(t, "shell-stats-finished")),
        (
            tr!(t, "shell-stats-days-of", read = s.days_read, days = s.days),
            tr!(t, "shell-stats-days-read"),
        ),
    ] {
        let cell = vbox(0);
        cell.add_css_class("ki-stat");
        cell.set_hexpand(true);
        let v = text(&value, &["ki-stat-number"]);
        v.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        cell.append(&v);
        cell.append(&text(&name, &[]));
        cell.set_accessible_role(gtk4::AccessibleRole::Group);
        cell.update_property(&[gtk4::accessible::Property::Label(&format!(
            "{name}: {value}" // text-check: not for people (joins two shown texts)
        ))]);
        numbers.append(&cell);
    }
    page.append(&numbers);

    // The chart.
    let chart = vbox(gap);
    chart.add_css_class("ki-group");
    chart.set_overflow(gtk4::Overflow::Hidden);
    chart.add_css_class("ki-chart");
    let plan = &shown.plan;
    let at = bar.filter(|b| *b < plan.bars.len()).unwrap_or(plan.current);
    let when = |i: usize| -> String {
        if i == plan.current && period == Period::Week {
            tr!(t, "shell-stats-today")
        } else {
            plan.labels.get(i).cloned().unwrap_or_default()
        }
    };
    let head = hbox(gap);
    let title = ui.heading(&match period {
        Period::Week => tr!(t, "shell-stats-per-day"),
        Period::Month => tr!(t, "shell-stats-per-week"),
        Period::Year => tr!(t, "shell-stats-per-month"),
    });
    title.set_hexpand(true);
    title.set_xalign(0.0);
    title.set_margin_bottom(0);
    head.append(&title);
    let value = text(
        &tr!(
            t,
            "shell-stats-bar-value",
            when = when(at),
            time = duration(t, s.bars.get(at).copied().unwrap_or(0))
        ),
        &[],
    );
    value.set_accessible_role(gtk4::AccessibleRole::Status);
    head.append(&value);
    chart.append(&head);
    let tall = (height * 17 / 100).max(ui.tokens.touch as i32 * 2);
    let most = s.bars.iter().copied().max().unwrap_or(0).max(1);
    // Twelve months need narrower gaps than seven days to fit across.
    let between = if s.bars.len() > 7 { gap / 2 } else { gap * 2 };
    let bars = hbox(between);
    bars.set_homogeneous(true);
    bars.add_css_class("ki-chart-bars");
    let labels = hbox(between);
    labels.set_homogeneous(true);
    for (i, secs) in s.bars.iter().enumerate() {
        let col = gtk4::Button::new();
        col.add_css_class("ki-chart-column");
        if i == at {
            col.add_css_class("selected");
        }
        col.set_size_request(-1, tall);
        let inner = vbox(0);
        inner.set_valign(gtk4::Align::End);
        let h = i32::try_from(i64::from(tall) * secs / most).unwrap_or(tall);
        if h > 0 {
            let fill = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            fill.add_css_class("ki-chart-bar");
            fill.set_size_request(-1, h.max(2));
            inner.append(&fill);
        }
        col.set_child(Some(&inner));
        let name = tr!(
            t,
            "shell-stats-bar-value",
            when = when(i),
            time = duration(t, *secs)
        );
        ui.named(&col, &name);
        col.update_state(&[gtk4::accessible::State::Selected(Some(i == at))]);
        let a = std::rc::Rc::clone(&actions);
        col.connect_clicked(move |_| (a.bar)(i));
        bars.append(&col);
        let l = text(
            plan.labels.get(i).map_or("", String::as_str),
            &["ki-chart-label"],
        );
        if i == at {
            l.add_css_class("selected");
        }
        l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        ui.decorative(&l);
        labels.append(&l);
    }
    chart.append(&bars);
    chart.append(&labels);
    page.append(&chart);

    // The books read most.
    if books.is_empty() {
        page.append(&ui.paragraph(&tr!(t, "shell-stats-nothing")));
        return;
    }
    let list = vbox(0);
    list.add_css_class("ki-group");
    list.set_overflow(gtk4::Overflow::Hidden);
    let thumb = ui.px(8.5);
    let used = page.measure(gtk4::Orientation::Vertical, width).1;
    let mut room = height - used - gap * 4;
    for (i, b) in books.iter().take(3).enumerate() {
        let row = gtk4::Button::new();
        row.add_css_class("ki-row");
        let inner = hbox(gap * 2);
        let pic = ui.book_cover(b.cover.as_deref(), &b.title, &b.author, false, thumb);
        pic.set_valign(gtk4::Align::Center);
        pic.set_margin_top(gap);
        pic.set_margin_bottom(gap);
        pic.set_can_target(false);
        inner.append(&pic);
        let words = vbox(0);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        let title = text(&b.title, &["ki-heading"]);
        title.set_xalign(0.0);
        title.set_margin_bottom(0);
        words.append(&title);
        if !b.author.is_empty() {
            let a = text(&b.author, &[]);
            a.set_xalign(0.0);
            words.append(&a);
        }
        inner.append(&words);
        let end = vbox(0);
        end.set_valign(gtk4::Align::Center);
        let time = duration(t, b.seconds);
        let tl = text(&time, &[]);
        tl.set_xalign(1.0);
        tl.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        end.append(&tl);
        let mut about = time;
        if b.finished {
            let f = tr!(t, "shell-status-finished");
            let fl = text(&f, &[]);
            fl.set_xalign(1.0);
            fl.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            end.append(&fl);
            about = format!("{about}, {f}"); // text-check: not for people (joins two shown texts)
        }
        inner.append(&end);
        row.set_child(Some(&inner));
        let name = if b.author.is_empty() {
            b.title.clone()
        } else {
            format!("{}, {}", b.title, b.author) // text-check: not for people (joins shown texts)
        };
        ui.named(&row, &name);
        row.update_property(&[gtk4::accessible::Property::Description(&about)]);
        let h = row.measure(gtk4::Orientation::Vertical, width).1;
        if i > 0 && h > room {
            break;
        }
        room -= h;
        let a = std::rc::Rc::clone(&actions);
        row.connect_clicked(move |_| (a.book)(i));
        list.append(&row);
    }
    page.append(&list);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_have_their_bars_and_days() {
        let Ok(now) = glib::DateTime::from_local(2026, 12, 28, 15, 30, 0.0) else {
            return;
        };
        let w = plan(Period::Week, &now).unwrap_or_default();
        assert_eq!(w.bars.len(), 7);
        assert_eq!(w.days, w.bars);
        assert_eq!(w.current, 6);
        assert!(w.bars[6].0 <= now.to_unix() && now.to_unix() < w.bars[6].1);
        let m = plan(Period::Month, &now).unwrap_or_default();
        assert_eq!(m.bars.len(), 4);
        assert_eq!(m.days.len(), 28);
        assert_eq!(m.bars[0].0, m.days[0].0);
        assert_eq!(m.bars[3].1, m.days[27].1);
        let y = plan(Period::Year, &now).unwrap_or_default();
        assert_eq!(y.bars.len(), 12);
        assert_eq!(y.current, 11);
        assert_eq!(y.days.len(), 362, "1 January to 28 December");
        assert!(y.bars[11].0 <= now.to_unix() && now.to_unix() < y.bars[11].1);
    }
}
