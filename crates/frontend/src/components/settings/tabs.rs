use leptos::prelude::*;

/// Focused sections inside the Settings modal and Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Subscriptions,
    Apis,
    Catalog,
    Backup,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 4] = [
        SettingsTab::Subscriptions,
        SettingsTab::Apis,
        SettingsTab::Catalog,
        SettingsTab::Backup,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            SettingsTab::Subscriptions => "subscriptions",
            SettingsTab::Apis => "apis",
            SettingsTab::Catalog => "catalog",
            SettingsTab::Backup => "backup",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SettingsTab::Subscriptions => "Subscriptions",
            SettingsTab::Apis => "APIs & Feeds",
            SettingsTab::Catalog => "Catalog",
            SettingsTab::Backup => "Backup",
        }
    }

    pub fn from_hash(hash: &str) -> Self {
        let clean = hash.trim_start_matches(['#', '/']).trim().to_lowercase();
        match clean.as_str() {
            "settings/backup" => SettingsTab::Backup,
            "settings/apis" => SettingsTab::Apis,
            "settings/catalog" => SettingsTab::Catalog,
            _ => SettingsTab::Subscriptions,
        }
    }
}

/// Midnight-styled tab bar for switching between Settings sections.
#[component]
pub fn SettingsTabsNav(active_tab: RwSignal<SettingsTab>) -> impl IntoView {
    view! {
        <nav class="settings-tabs-nav" role="tablist" aria-label="Settings Sections">
            {SettingsTab::ALL.into_iter().map(|tab| {
                let tab_key = tab.as_str();
                let tab_label = tab.label();
                view! {
                    <button
                        type="button"
                        role="tab"
                        data-settings-tab=tab_key
                        class=move || {
                            if active_tab.get() == tab {
                                "settings-tab-btn active"
                            } else {
                                "settings-tab-btn"
                            }
                        }
                        aria-selected=move || if active_tab.get() == tab { "true" } else { "false" }
                        on:click=move |_| active_tab.set(tab)
                    >
                        {tab_label}
                    </button>
                }
            }).collect_view()}
        </nav>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn settings_tab_parses_hashes_and_renders_without_disabled() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        assert_eq!(SettingsTab::default(), SettingsTab::Subscriptions);
        assert_eq!(
            SettingsTab::from_hash("settings/backup"),
            SettingsTab::Backup
        );
        assert_eq!(SettingsTab::from_hash("#settings/apis"), SettingsTab::Apis);
        assert_eq!(
            SettingsTab::from_hash("/settings/catalog"),
            SettingsTab::Catalog
        );
        assert_eq!(
            SettingsTab::from_hash("settings"),
            SettingsTab::Subscriptions
        );

        let active = RwSignal::new(SettingsTab::Subscriptions);
        let html = SettingsTabsNav(SettingsTabsNavProps { active_tab: active })
            .into_view()
            .to_html();
        assert!(html.contains("Subscriptions"));
        assert!(html.contains("APIs &amp; Feeds") || html.contains("APIs & Feeds"));
        assert!(html.contains("Catalog"));
        assert!(html.contains("Backup"));
        assert!(html.contains(r#"data-settings-tab="subscriptions""#));
        assert!(!html.contains("disabled"));

        active.set(SettingsTab::Backup);
        let html_backup = SettingsTabsNav(SettingsTabsNavProps { active_tab: active })
            .into_view()
            .to_html();
        assert!(html_backup.contains(r#"class="settings-tab-btn active""#));
        assert!(html_backup.contains(r#"data-settings-tab="backup""#));
        assert!(html_backup.contains(r#"aria-selected="true""#));
    }
}
