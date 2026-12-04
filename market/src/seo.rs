use serde_json::json;

use crate::{esc, PresetOut};

pub const DEFAULT_ORIGIN: &str = "https://nihilist.site";

pub enum Page<'a> {
    Catalog,
    Filter,
    Search,
    Help,
    Preset(&'a PresetOut),
    Profile,
    Login,
    Missing,
}

pub struct Metadata {
    pub title: String,
    pub tags: String,
}

impl Page<'_> {
    pub fn metadata(&self, base: &str, lang: &str) -> Metadata {
        let en = lang == "en";
        let local = |ru, english| if en { english } else { ru };
        let catalog = local("Пресеты для сайтов", "Website presets");
        let catalog_description = local(
            "NIHILIST — каталог пресетов для сайтов. Меняйте интерфейс Яндекс Музыки, VK, Spotify, Telegram и YouTube через расширение для Chrome или создавайте свои пресеты.",
            "NIHILIST is a catalog of website presets. Customize Yandex Music, VK, Spotify, Telegram and YouTube with the Chrome extension, or create your own presets.",
        );
        let og_default = "/social-preview.jpg";
        let (label, description, suffix, image, index, alternates) = match self {
            Self::Catalog => (catalog.to_owned(), catalog_description.to_owned(), String::new(), og_default, true, true),
            Self::Filter => (catalog.to_owned(), catalog_description.to_owned(), String::new(), og_default, true, false),
            Self::Search => (local("Поиск пресетов", "Search presets").to_owned(), catalog_description.to_owned(), String::new(), og_default, false, false),
            Self::Help => (
                local("Как пользоваться NIHILIST", "How to use NIHILIST").to_owned(),
                local(
                    "Как установить расширение NIHILIST для Chrome, применить пресет из каталога, вернуть исходный интерфейс сайта и создать собственный пресет.",
                    "Install the NIHILIST Chrome extension, apply a preset from the catalog, restore the original site interface and create your own preset.",
                ).to_owned(),
                "/help".to_owned(), og_default, true, true,
            ),
            Self::Preset(preset) => {
                let target = if preset.host == "*" { local("любого сайта", "any website") } else { &preset.host };
                let fallback = if en {
                    format!("{} is a NIHILIST preset for {target}.", preset.name)
                } else {
                    format!("{} — пресет NIHILIST для {target}.", preset.name)
                };
                let description = if preset.description.trim().is_empty() {
                    fallback
                } else {
                    crate::blurb(lang, &preset.name, &preset.description)
                };
                (preset.name.clone(), description, format!("/preset/{}", preset.id), preset.artwork.as_deref().unwrap_or(og_default), preset.public, preset.public)
            }
            Self::Profile => (local("Профиль", "Profile").to_owned(), String::new(), "/my".to_owned(), og_default, false, false),
            Self::Login => (local("Вход", "Sign in").to_owned(), String::new(), "/login".to_owned(), og_default, false, false),
            Self::Missing => (local("Пресет не найден", "Preset not found").to_owned(), String::new(), String::new(), og_default, false, false),
        };
        let title = format!("{label} | NIHILIST");
        if !index {
            return Metadata {
                title,
                tags: r#"<meta data-seo name="robots" content="noindex,follow">"#.to_owned(),
            };
        }

        let canonical = format!("{base}/{lang}{suffix}");
        let image_url = format!("{base}{image}");
        let description = esc(description.trim());
        let title_attr = esc(&title);
        let canonical_attr = esc(&canonical);
        let image_attr = esc(&image_url);
        let locale = local("ru_RU", "en_US");
        let alternate_locale = local("en_US", "ru_RU");
        let image_size = if image == og_default {
            r#"<meta data-seo property="og:image:width" content="1200"><meta data-seo property="og:image:height" content="630">"#
        } else {
            ""
        };
        let mut tags = format!(
            r#"<meta data-seo name="description" content="{description}">
<link data-seo rel="canonical" href="{canonical_attr}">
<meta data-seo name="robots" content="max-image-preview:large">
<meta data-seo property="og:type" content="website">
<meta data-seo property="og:site_name" content="NIHILIST">
<meta data-seo property="og:locale" content="{locale}">
<meta data-seo property="og:locale:alternate" content="{alternate_locale}">
<meta data-seo property="og:title" content="{title_attr}">
<meta data-seo property="og:description" content="{description}">
<meta data-seo property="og:url" content="{canonical_attr}">
<meta data-seo property="og:image" content="{image_attr}">
<meta data-seo property="og:image:alt" content="{}">
{image_size}
<meta data-seo name="twitter:card" content="summary_large_image">
<meta data-seo name="twitter:title" content="{title_attr}">
<meta data-seo name="twitter:description" content="{description}">
<meta data-seo name="twitter:image" content="{image_attr}">"#,
            esc(&label)
        );
        if alternates {
            for alternate in ["ru", "en", "x-default"] {
                let target = if alternate == "x-default" { "ru" } else { alternate };
                tags.push_str(&format!(
                    r#"<link data-seo rel="alternate" hreflang="{alternate}" href="{}">"#,
                    esc(&format!("{base}/{target}{suffix}"))
                ));
            }
        }
        let markup = match self {
            Self::Catalog => Some(json!({
                "@context": "https://schema.org",
                "@type": "WebSite",
                "name": "NIHILIST",
                "url": base,
                "inLanguage": ["ru", "en"]
            })),
            Self::Help | Self::Preset(_) => Some(json!({
                "@context": "https://schema.org",
                "@type": "BreadcrumbList",
                "itemListElement": [
                    {"@type": "ListItem", "position": 1, "name": catalog, "item": format!("{base}/{lang}")},
                    {"@type": "ListItem", "position": 2, "name": label, "item": canonical}
                ]
            })),
            _ => None,
        };
        if let Some(markup) = markup {
            let payload = markup.to_string().replace('<', "\\u003c");
            tags.push_str(&format!(r#"<script data-seo type="application/ld+json">{payload}</script>"#));
        }
        Metadata { title, tags }
    }
}

pub fn sitemap(base: &str, base_pages: bool, presets: &[i64]) -> String {
    let mut xml = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#);
    let mut add = |suffix: &str| {
        for lang in ["ru", "en"] {
            xml.push_str(&format!("<url><loc>{}</loc></url>", esc(&format!("{base}/{lang}{suffix}"))));
        }
    };
    if base_pages {
        add("");
        add("/help");
    }
    for id in presets {
        add(&format!("/preset/{id}"));
    }
    xml.push_str("</urlset>");
    xml
}
