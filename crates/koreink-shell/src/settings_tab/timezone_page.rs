// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Storage and Time > Time Zone (docs/25, D109): Set Automatically, a search, then
//! countries and their cities, or parts of the world and their cities where tzdata's table has
//! no countries.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::timezone::{self, Zone};
use crate::ui::{Group, Ui};

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ZoneList {
    /// Countries, or parts of the world.
    Top,
    /// The zones of one country, by its two letters.
    Country(String),
    /// The zones of one part of the world, such as `Europe`.
    Region(String),
}

impl SettingsTab {
    fn zone_words(&self, z: &Zone, names: &std::collections::HashMap<String, String>) -> String {
        match z.countries.first().and_then(|c| names.get(c)) {
            Some(country) => tr!(
                self.text,
                "shell-zone-city-country",
                city = z.city(),
                country = timezone::translated(country)
            ),
            None => z.city(),
        }
    }

    fn choose_zone(self: &Rc<Self>, id: String) {
        let me = Rc::clone(self);
        let city = id.rsplit('/').next().unwrap_or(&id).replace('_', " ");
        timezone::set(&id, move |ok| {
            let said = if ok {
                tr!(me.text, "shell-zone-set", city = city.as_str())
            } else {
                tr!(me.text, "shell-zone-not-set")
            };
            // Back to Storage and Time, which shows the new zone.
            me.stack
                .borrow_mut()
                .retain(|s| !matches!(s, Screen::TimeZone(_)));
            me.note.replace(Some(said));
            let f = me.bar_changed.borrow().clone();
            if let Some(f) = f {
                f();
            }
            me.redraw();
        });
    }

    pub(super) fn timezone_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        list: &ZoneList,
        height: i32,
    ) {
        let t = &self.text;
        let zones = timezone::zones();
        let names = timezone::country_names();
        let title = match list {
            ZoneList::Top => tr!(t, "shell-settings-zone"),
            ZoneList::Country(c) => names
                .get(c)
                .map_or_else(|| c.clone(), |n| timezone::translated(n)),
            ZoneList::Region(r) => r.replace('_', " "),
        };
        page.append(&self.title_row(ui, &title));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        if *list == ZoneList::Top {
            if crate::geo::available()
                && let Some(path) = crate::settings::path()
            {
                let on = crate::settings::flag(&path, "zone_auto");
                let row = ui.switch_row(&tr!(t, "shell-zone-auto"), on);
                if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                    sw.connect_toggled(move |b| {
                        let _ = crate::settings::save_flag(&path, "zone_auto", b.is_active());
                    });
                }
                parts.push(
                    ui.list(vec![Group {
                        heading: None,
                        rows: vec![row.upcast()],
                    }])
                    .upcast(),
                );
                parts.push(self.para(ui, &tr!(t, "shell-zone-auto-note")).upcast());
            }
            let search = ui.field();
            let words = tr!(t, "shell-zone-search");
            ui.named(&search, &words);
            search.set_placeholder_text(Some(&words));
            if let Some(f) = self.zone_filter.borrow().as_ref() {
                search.set_text(f);
            }
            let me = Rc::clone(self);
            search.connect_activate(move |e| {
                let text = e.text().trim().to_owned();
                me.zone_filter.replace((!text.is_empty()).then_some(text));
                me.sub_page.set(1);
                me.redraw();
            });
            parts.push(search.upcast());
        }
        let filter = self
            .zone_filter
            .borrow()
            .clone()
            .filter(|_| *list == ZoneList::Top)
            .map(|f| f.to_lowercase());
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let zone_row = |me: &Rc<Self>, z: &Zone| {
            let b = ui.row(&me.zone_words(z, &names), "", false);
            let me = Rc::clone(me);
            let id = z.id.clone();
            b.connect_clicked(move |_| me.choose_zone(id.clone()));
            b.upcast::<gtk4::Widget>()
        };
        let by_country = zones.iter().any(|z| !z.countries.is_empty());
        match (list, filter) {
            (ZoneList::Top, Some(f)) => {
                let mut found: Vec<&Zone> = zones
                    .iter()
                    .filter(|z| {
                        z.city().to_lowercase().contains(&f)
                            || z.id.to_lowercase().contains(&f)
                            || z.countries.iter().any(|c| {
                                names.get(c).is_some_and(|n| {
                                    n.to_lowercase().contains(&f)
                                        || timezone::translated(n).to_lowercase().contains(&f)
                                })
                            })
                    })
                    .collect();
                found.sort_by_key(|z| z.city());
                rows.extend(found.into_iter().map(|z| zone_row(self, z)));
                if rows.is_empty() {
                    parts.push(self.para(ui, &tr!(t, "shell-zone-none")).upcast());
                }
            }
            (ZoneList::Top, None) if by_country => {
                let mut codes: Vec<String> =
                    zones.iter().flat_map(|z| z.countries.clone()).collect();
                codes.sort();
                codes.dedup();
                let mut shown: Vec<(String, String)> = codes
                    .into_iter()
                    .map(|c| {
                        let name = names
                            .get(&c)
                            .map_or_else(|| c.clone(), |n| timezone::translated(n));
                        (name, c)
                    })
                    .collect();
                shown.sort();
                for (name, code) in shown {
                    let here: Vec<&Zone> = zones
                        .iter()
                        .filter(|z| z.countries.contains(&code))
                        .collect();
                    let one = (here.len() == 1).then(|| here[0].id.clone());
                    let b = ui.row(&name, "", one.is_none());
                    let me = Rc::clone(self);
                    b.connect_clicked(move |_| match &one {
                        Some(id) => me.choose_zone(id.clone()),
                        None => me.open(Screen::TimeZone(ZoneList::Country(code.clone()))),
                    });
                    rows.push(b.upcast());
                }
            }
            (ZoneList::Top, None) => {
                let mut regions: Vec<String> =
                    zones.iter().map(|z| z.region().to_owned()).collect();
                regions.sort();
                regions.dedup();
                for r in regions {
                    let b = ui.row(&r.replace('_', " "), "", true);
                    self.opens(&b, Screen::TimeZone(ZoneList::Region(r)));
                    rows.push(b.upcast());
                }
            }
            (ZoneList::Country(c), _) => {
                let mut here: Vec<&Zone> =
                    zones.iter().filter(|z| z.countries.contains(c)).collect();
                here.sort_by_key(|z| z.city());
                for z in here {
                    // tzdata's note tells cities of one country apart, such as "most of Spain".
                    let b = ui.row(&z.city(), &z.note, false);
                    let me = Rc::clone(self);
                    let id = z.id.clone();
                    b.connect_clicked(move |_| me.choose_zone(id.clone()));
                    rows.push(b.upcast());
                }
            }
            (ZoneList::Region(r), _) => {
                let mut here: Vec<&Zone> = zones.iter().filter(|z| z.region() == r).collect();
                here.sort_by_key(|z| z.city());
                rows.extend(here.into_iter().map(|z| zone_row(self, z)));
            }
        }
        if !rows.is_empty() {
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }
}
