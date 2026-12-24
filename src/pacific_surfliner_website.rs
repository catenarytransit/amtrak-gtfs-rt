use gtfs_realtime::FeedEntity;
use gtfs_structures::Gtfs;
use scraper::{Html, Selector};

const ADVISORIES_URL: &str =
    "https://www.pacificsurfliner.com/plan-your-trip/alerts/travel-advisories/";

pub async fn fetch_pacific_surfliner_advisories(
    client: &reqwest::Client,
    gtfs: &Gtfs,
) -> Result<Vec<FeedEntity>, Box<dyn std::error::Error + Sync + Send>> {
    let resp = client
        .get(ADVISORIES_URL)
        .send()
        .await?
        .error_for_status()?;
    let text = resp.text().await?;

    // Find Pacific Surfliner route ID
    let route_id = gtfs
        .routes
        .values()
        .find(|r| r.long_name.as_deref() == Some("Pacific Surfliner"))
        .map(|r| r.id.clone());

    if route_id.is_none() {
        return Ok(vec![]);
    }

    Ok(parse_pacific_surfliner_advisories(&text, route_id))
}

pub fn parse_pacific_surfliner_advisories(text: &str, route_id: Option<String>) -> Vec<FeedEntity> {
    let document = Html::parse_document(text);
    let mut alerts = parse_track_work_accordion(&document, &route_id);

    let h4_selector = Selector::parse("h4").unwrap();
    // let strong_selector = Selector::parse("strong").unwrap(); // No longer used for simple contains check
    // let orange_selector = Selector::parse(".u-textColor--orange").unwrap();

    for h4 in document.select(&h4_selector) {
        // Headings inside a modern panel are part of the advisory body.
        if h4
            .ancestors()
            .filter_map(scraper::ElementRef::wrap)
            .any(|ancestor| {
                ancestor
                    .value()
                    .classes()
                    .any(|class| class == "Accordion-content")
            })
        {
            continue;
        }
        let mut current_node = h4.next_sibling();

        let header_text_all = h4
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let is_strict_section = header_text_all.contains("Service Updates")
            || header_text_all.contains("Station Notices");

        while let Some(node) = current_node {
            if let Some(element) = scraper::ElementRef::wrap(node) {
                if element.value().name() == "h4" {
                    break; // Next category
                }

                let check_starts_with_strong = || {
                    for child in element.children() {
                        if let Some(child_el) = scraper::ElementRef::wrap(child) {
                            if child_el.value().name() == "strong" {
                                return true;
                            }
                            // If we hit another element before strong, we assume it's not a strong-start title
                            // unless that element is just a wrapper? assuming direct strong for now as per observation.
                            return false;
                        } else if let Some(child_text) = child.value().as_text() {
                            if !child_text.trim().is_empty() {
                                return false;
                            }
                        }
                    }
                    false
                };

                // Check if this element initiates an alert (Title)
                let is_strong = check_starts_with_strong();
                let is_orange = element
                    .value()
                    .classes()
                    .any(|c| c == "u-textColor--orange");

                // Strict rules: only orange text counts as title in specified sections
                let is_title = if is_strict_section {
                    is_orange
                } else {
                    is_strong || is_orange
                };

                if is_title {
                    let title_text = element
                        .text()
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");

                    if !title_text.is_empty() {
                        let mut description = String::new();

                        // Consume siblings until next title or header
                        let mut content_sibling = element.next_sibling();
                        while let Some(sib_node) = content_sibling {
                            if let Some(sib) = scraper::ElementRef::wrap(sib_node) {
                                if sib.value().name() == "h4" {
                                    break;
                                }

                                // Check if this is a subheader (Southbound/Northbound)
                                // Use consistent title check logic for current section

                                let check_sib_starts_with_strong = || {
                                    for child in sib.children() {
                                        if let Some(child_el) = scraper::ElementRef::wrap(child) {
                                            if child_el.value().name() == "strong" {
                                                return true;
                                            }
                                            return false;
                                        } else if let Some(child_text) = child.value().as_text() {
                                            if !child_text.trim().is_empty() {
                                                return false;
                                            }
                                        }
                                    }
                                    false
                                };

                                let sib_is_strong = check_sib_starts_with_strong();
                                let sib_is_orange =
                                    sib.value().classes().any(|c| c == "u-textColor--orange");
                                let sib_is_title_candidate = if is_strict_section {
                                    sib_is_orange
                                } else {
                                    sib_is_strong || sib_is_orange
                                };

                                if sib_is_title_candidate {
                                    let header_text = sib
                                        .text()
                                        .collect::<String>()
                                        .split_whitespace()
                                        .collect::<Vec<_>>()
                                        .join(" ");

                                    let lower_text = header_text.to_lowercase();
                                    // always merge Southbound/Northbound, regardless of strictly being a title or not?
                                    // Actually, if it MATCHES title criteria, we check if it's South/North.
                                    // If yes, merge. If no, break (new alert).

                                    if lower_text.contains("southbound")
                                        || lower_text.contains("northbound")
                                    {
                                        description.push_str("\n### ");
                                        description.push_str(&header_text);
                                        description.push_str("\n\n");
                                    } else {
                                        break; // It's a new alert
                                    }
                                } else {
                                    let text = sib
                                        .text()
                                        .collect::<String>()
                                        .split_whitespace()
                                        .collect::<Vec<_>>()
                                        .join(" ");

                                    if !text.is_empty() {
                                        if sib.value().name() == "ul" {
                                            // format list items
                                            for li in sib.select(&Selector::parse("li").unwrap()) {
                                                let li_text = li
                                                    .text()
                                                    .collect::<String>()
                                                    .split_whitespace()
                                                    .collect::<Vec<_>>()
                                                    .join(" ");
                                                description.push_str(&format!("- {}\n", li_text));
                                            }
                                        } else {
                                            description.push_str(&text);
                                            description.push_str("\n\n");
                                        }
                                    }
                                }
                            }

                            content_sibling = sib_node.next_sibling();
                        }

                        alerts.push(make_alert(title_text, description, route_id.clone()));
                        current_node = content_sibling;
                        continue;
                    }
                }
            }

            current_node = node.next_sibling();
        }
    }

    alerts
}

// The current page uses one accordion panel per advisory. The panel content
// is present in the HTML even when aria-expanded is false.
fn parse_track_work_accordion(document: &Html, route_id: &Option<String>) -> Vec<FeedEntity> {
    let items = Selector::parse(
        "ul.Accordion[aria-label='Accordion for Track Work and Service Alerts'] > li",
    )
    .unwrap();
    let buttons = Selector::parse("button.Accordion-header").unwrap();
    let panels = Selector::parse(".Accordion-content").unwrap();
    let mut alerts: Vec<FeedEntity> = Vec::new();
    for item in document.select(&items) {
        let Some(button) = item.select(&buttons).next() else {
            continue;
        };
        let title = button
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }
        let panel_id = button.value().attr("aria-controls");
        let panel = item
            .select(&panels)
            .find(|panel| panel_id.is_none() || panel.value().attr("id") == panel_id);
        let mut description = String::new();
        if let Some(panel) = panel {
            append_panel_text(panel, &mut description);
        }
        let description = description
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        // Do not discard an advisory if its detail panel is missing or empty.
        let description = if description.is_empty() {
            title.clone()
        } else {
            description
        };
        let mut alert = make_alert(title, description, route_id.clone());

        // GTFS-RT entity IDs must be unique even if two accordion entries have
        // the same title. Keep the existing title-based ID in the usual case.
        let base_id = alert.id.clone();
        let mut suffix = 2;
        while alerts.iter().any(|existing| existing.id == alert.id) {
            alert.id = format!("{base_id}_{suffix}");
            suffix += 1;
        }
        alerts.push(alert);
    }
    alerts
}

// Walk the panel rather than treating bold text as a new alert. Preserve the
// reading order of nested paragraphs, lists, inline emphasis and line breaks.
fn append_panel_text(element: scraper::ElementRef<'_>, output: &mut String) {
    let tag = element.value().name();
    if matches!(tag, "script" | "style") {
        return;
    }
    if tag == "br" {
        output.push('\n');
        return;
    }
    let block = matches!(
        tag,
        "p" | "div" | "ul" | "ol" | "li" | "h2" | "h3" | "h4" | "h5" | "h6"
    );
    if block {
        output.push('\n');
    }
    if tag == "li" {
        output.push_str("- ");
    }
    for child in element.children() {
        if let Some(child_element) = scraper::ElementRef::wrap(child) {
            append_panel_text(child_element, output);
        } else if let Some(text) = child.value().as_text() {
            output.push_str(text);
        }
    }
    if block {
        output.push('\n');
    }
}

fn make_alert(title_text: String, description: String, route_id: Option<String>) -> FeedEntity {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    title_text.hash(&mut hasher);
    let id_hash = hasher.finish();

    let id = format!("PAC_SURF_{}", id_hash);

    FeedEntity {
        id,
        is_deleted: Some(false),
        trip_update: None,
        vehicle: None,
        stop: None,
        shape: None,
        trip_modifications: None,
        alert: Some(gtfs_realtime::Alert {
            active_period: vec![],
            informed_entity: vec![gtfs_realtime::EntitySelector {
                agency_id: None,
                route_id,
                route_type: None,
                trip: None,
                stop_id: None,
                direction_id: None,
            }],
            cause: Some(1),  // Unknown cause
            effect: Some(8), // Unknown effect
            url: Some(gtfs_realtime::TranslatedString {
                translation: vec![gtfs_realtime::translated_string::Translation {
                    text: ADVISORIES_URL.to_string(),
                    language: Some("en".to_string()),
                }],
            }),
            header_text: Some(gtfs_realtime::TranslatedString {
                translation: vec![
                    gtfs_realtime::translated_string::Translation {
                        text: title_text,
                        language: Some("en".to_string()),
                    },
                ],
            }),
            description_text: Some(gtfs_realtime::TranslatedString {
                translation: vec![
                    gtfs_realtime::translated_string::Translation {
                        text: description.trim().to_string(),
                        language: Some("en".to_string()),
                    },
                ],
            }),
            tts_header_text: None,
            tts_description_text: None,
            severity_level: None,
            image: None,
            image_alternative_text: None,
            cause_detail: None,
            effect_detail: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_track_work_accordion_publishes_every_advisory() {
        // The production page uses section > h2 + div > ul.Accordion > li.
        // Closed panels are already present in the HTML, with nested markup.
        let html = r#"
        <section class="Block">
            <h2>Track Work and Service Alerts</h2>
            <div><ul class="Accordion" aria-label="Accordion for Track Work and Service Alerts">
                <li>
                    <button class="Accordion-header" aria-controls="accordion-8156-0" aria-expanded="false">Holiday bus bridge - December 23–25, 2026</button>
                    <div class="Accordion-content" id="accordion-8156-0" aria-hidden="true">
                        <p>Connecting buses will run.</p>
                        <p><strong>Southbound travel</strong></p>
                        <ul><li>Transfer at Irvine.</li><li>Board a train at Oceanside.</li></ul>
                        <p><strong>San Clemente Pier</strong><br>No service.</p>
                        <h4>Other details</h4><p><strong>Train 785</strong></p><p>May be delayed.</p>
                    </div>
                </li>
                <li>
                    <button class="Accordion-header" aria-controls="accordion-8156-1" aria-expanded="false">Service delays - Ongoing</button>
                    <div class="Accordion-content" id="accordion-8156-1" aria-hidden="true"><p>Allow extra time.</p></div>
                </li>
                <li>
                    <button class="Accordion-header" aria-controls="accordion-8156-2" aria-expanded="false">Service restoration - December 20, 2026</button>
                    <div class="Accordion-content" id="accordion-8156-2" aria-hidden="true"><div><p>Trains have resumed.</p></div><div><p>Minor delays may occur.</p></div></div>
                </li>
                <li>
                    <button class="Accordion-header" aria-controls="accordion-8156-3" aria-expanded="false">Full closure - January 9–10, 2027</button>
                    <div class="Accordion-content" id="accordion-8156-3" aria-hidden="true"><p>No trains will run.</p><p><strong>Scheduled work:</strong></p><p><strong>San Diego County:</strong> Track maintenance.</p></div>
                </li>
            </ul></div>
        </section>
        <section class="Block">
            <h2>Schedule Changes</h2>
            <ul class="Accordion" aria-label="Accordion for Schedule Changes">
                <li><button class="Accordion-header" aria-controls="schedule">Regular schedule</button>
                    <div class="Accordion-content" id="schedule"><p>Normal service.</p></div></li>
            </ul>
        </section>
        "#;
        let entities = parse_pacific_surfliner_advisories(html, Some("PS".to_string()));
        assert_eq!(entities.len(), 4);
        let expected = [
            ("Holiday bus bridge", "Transfer at Irvine."),
            ("Service delays", "Allow extra time."),
            ("Service restoration", "Minor delays may occur."),
            ("Full closure", "San Diego County: Track maintenance."),
        ];
        for (entity, (title, detail)) in entities.iter().zip(expected) {
            let alert = entity.alert.as_ref().unwrap();
            assert!(
                alert.header_text.as_ref().unwrap().translation[0]
                    .text
                    .starts_with(title)
            );
            assert!(
                alert.description_text.as_ref().unwrap().translation[0]
                    .text
                    .contains(detail)
            );
            assert_eq!(alert.informed_entity[0].route_id.as_deref(), Some("PS"));
            assert_eq!(
                alert.url.as_ref().unwrap().translation[0].text,
                ADVISORIES_URL
            );
            assert!(alert.active_period.is_empty());
        }
        let first = &entities[0]
            .alert
            .as_ref()
            .unwrap()
            .description_text
            .as_ref()
            .unwrap()
            .translation[0]
            .text;
        assert!(first.contains("- Transfer at Irvine.\n- Board a train at Oceanside."));
        assert!(first.contains("San Clemente Pier\nNo service."));
        assert!(first.contains("Train 785\nMay be delayed."));
        assert!(!first.contains("Allow extra time."));
        let ids: std::collections::HashSet<_> = entities.iter().map(|e| &e.id).collect();
        assert_eq!(ids.len(), 4);
        let next = parse_pacific_surfliner_advisories(html, Some("PS".to_string()));
        assert!(entities.iter().zip(next.iter()).all(|(a, b)| a.id == b.id));
    }

    #[test]
    fn test_track_work_accordion_keeps_repeated_titles_and_empty_panels() {
        let html = r#"
        <ul class="Accordion" aria-label="Accordion for Track Work and Service Alerts">
            <li><button class="Accordion-header" aria-controls="a">Track work</button>
                <div class="Accordion-content" id="a">First notice.</div></li>
            <li><button class="Accordion-header" aria-controls="b">Track work</button>
                <div class="Accordion-content" id="b"></div></li>
        </ul>
        "#;
        let entities = parse_pacific_surfliner_advisories(html, Some("PS".to_string()));
        assert_eq!(entities.len(), 2);
        assert_ne!(entities[0].id, entities[1].id);
        let alert = entities[1].alert.as_ref().unwrap();
        assert_eq!(
            alert.description_text.as_ref().unwrap().translation[0].text,
            "Track work"
        );
    }

    #[test]
    fn test_strict_grouping_station_notices() {
        let html = r#"
        <div class="ContentWidth ContentArea">
            <div>
                <h4><span class="u-textColor--darkBlue" style="text-decoration: underline;">Station Notices</span></h4>
                
                <p class="u-textColor--orange"><strong>IRVINE TRAIN STATION ELEVATOR MAINTENANCE</strong></p>
                <p><em>Updated December 16, 2025</em></p>
                <p>The City of Irvine will perform upcoming maintenance...</p>
                <p><strong>1/7/26 – (All Day)</strong>&nbsp;</p>
                <p>&nbsp;</p>
                
                <p class="u-textColor--orange"><strong>PARKING LOT CLOSED AT GUADALUPE STATION</strong></p>
                <p><em>Updated December 3, 2025</em></p>
                <p>Guadalupe Station Parking Lot...</p>
                
                <p class="u-textColor--orange"><strong>TEMPORARY TICKET WINDOW CLOSURES</strong></p>
                <p>Pacific Surfliner trains continue to serve all stations...</p>
                <ul>
                    <li><strong>San Juan Capistrano</strong>: Nearest staffed station is Anaheim</li>
                    <li><strong>Santa Ana</strong>: Nearest staffed station is Anaheim</li>
                </ul>
                <p><strong>Solana Beach</strong>:</p>
                <ul>
                    <li>Nearest staffed station is Santa Fe Depot...</li>
                </ul>
            </div>
        </div>
        "#;

        let alerts = parse_pacific_surfliner_advisories(html, Some("route_id".to_string()));

        // Expected alerts:
        // 1. IRVINE TRAIN STATION ELEVATOR MAINTENANCE
        // 2. PARKING LOT CLOSED AT GUADALUPE STATION
        // 3. TEMPORARY TICKET WINDOW CLOSURES

        assert_eq!(alerts.len(), 3);

        // Verify specifics
        assert_eq!(
            alerts[0]
                .alert
                .as_ref()
                .unwrap()
                .header_text
                .as_ref()
                .unwrap()
                .translation[0]
                .text,
            "IRVINE TRAIN STATION ELEVATOR MAINTENANCE"
        );
        // Verify that the bold "1/7/26 – (All Day)" was merged into description, not seemingly a new alert
        let desc0 = &alerts[0]
            .alert
            .as_ref()
            .unwrap()
            .description_text
            .as_ref()
            .unwrap()
            .translation[0]
            .text;
        assert!(desc0.contains("1/7/26 – (All Day)"));

        assert_eq!(
            alerts[2]
                .alert
                .as_ref()
                .unwrap()
                .header_text
                .as_ref()
                .unwrap()
                .translation[0]
                .text,
            "TEMPORARY TICKET WINDOW CLOSURES"
        );
        let desc2 = &alerts[2]
            .alert
            .as_ref()
            .unwrap()
            .description_text
            .as_ref()
            .unwrap()
            .translation[0]
            .text;
        // Verify nested bold items are part of description
        assert!(desc2.contains("San Juan Capistrano"));
        assert!(desc2.contains("Solana Beach"));
    }

    #[test]
    fn test_normal_grouping_track_closures() {
        let html = r#"
        <div class="ContentWidth ContentArea">
            <div>
                <h4><span class="u-textColor--darkBlue" style="text-decoration: underline;">Track Closures</span></h4>
                <p><strong>Temporary Track Closure January 6</strong></p>
                <p>Due to weather-related track damage...</p>
            </div>
        </div>
        "#;

        let alerts = parse_pacific_surfliner_advisories(html, Some("route_id".to_string()));

        // Should catch the bold title even if not orange
        assert_eq!(alerts.len(), 1);
        assert_eq!(
            alerts[0]
                .alert
                .as_ref()
                .unwrap()
                .header_text
                .as_ref()
                .unwrap()
                .translation[0]
                .text,
            "Temporary Track Closure January 6"
        );
    }

    #[test]
    fn test_merge_non_start_strong() {
        let html = r#"
        <div class="ContentWidth ContentArea">
            <div>
                <h4><span class="u-textColor--darkBlue" style="text-decoration: underline;">Track Closures</span></h4>
                <p><strong>Temporary Track Closure</strong></p>
                <p>Description text.</p>
                <p>The <strong>bus connections</strong> will be as follows:</p>
                <p>More description.</p>
            </div>
        </div>
        "#;

        let alerts = parse_pacific_surfliner_advisories(html, Some("route_id".to_string()));

        // Should be 1 alert. "The bus connections..." should be merged.
        assert_eq!(alerts.len(), 1);
        assert_eq!(
            alerts[0]
                .alert
                .as_ref()
                .unwrap()
                .header_text
                .as_ref()
                .unwrap()
                .translation[0]
                .text,
            "Temporary Track Closure"
        );

        let desc = &alerts[0]
            .alert
            .as_ref()
            .unwrap()
            .description_text
            .as_ref()
            .unwrap()
            .translation[0]
            .text;
        assert!(desc.contains("The bus connections will be as follows"));
    }
}
