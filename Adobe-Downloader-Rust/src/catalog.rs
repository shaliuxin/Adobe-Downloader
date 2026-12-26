use crate::api::normalize_language;
use crate::model::{Dependency, UniqueProduct, VersionInfo};
use roxmltree::Node;
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct ParsedCatalog {
    pub products: std::collections::HashMap<String, UniqueProduct>,
    pub cdn: String,
    pub channel_counts: Vec<(String, usize)>,
}

fn text_of<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
        .and_then(|c| c.text())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

pub fn parse_catalog(xml_bytes: &[u8], platform: &str) -> Result<ParsedCatalog, String> {
    let xml = std::str::from_utf8(xml_bytes).map_err(|e| format!("目录不是 UTF-8：{}", e))?;
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("解析产品目录失败：{}", e))?;
    let root = doc.root_element();
    let mut cdn = String::new();
    let mut products: std::collections::HashMap<String, UniqueProduct> = std::collections::HashMap::new();
    let mut channel_counts = Vec::new();

    for channel in root
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "channel")
    {
        let channel_name = channel.attribute("name").unwrap_or("").to_string();
        if cdn.is_empty() {
            if let Some(secure) = channel
                .children()
                .find(|n| n.is_element() && n.tag_name().name() == "cdn")
                .and_then(|c| text_of(c, "secure"))
            {
                cdn = secure.to_string();
            }
        }
        if channel_name != "ccm" && channel_name != "sti" && channel_name != "nocc" {
            continue;
        }
        let mut count = 0usize;
        for prod in channel
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "products")
            .flat_map(|n| n.children().filter(|c| c.is_element() && c.tag_name().name() == "product"))
        {
            let Some(sap) = prod.attribute("id") else { continue };
            let Some(version) = prod.attribute("version") else { continue };
            if sap.is_empty() || version.is_empty() {
                continue;
            }
            count += 1;
            let display_name = text_of(prod, "displayName")
                .or_else(|| text_of(prod, "displayname"))
                .unwrap_or(sap)
                .to_string();
            let family = text_of(prod, "family").unwrap_or("").to_string();
            let categories: Vec<String> = prod
                .children()
                .find(|n| n.is_element() && n.tag_name().name() == "categories")
                .map(|cat| {
                    cat.children()
                        .filter(|n| n.is_element() && n.tag_name().name() == "category")
                        .filter_map(|n| n.text().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            let icon_url = prod
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "icon")
                .find(|n| {
                    matches!(
                        n.attribute("size"),
                        Some("96x96" | "192x192" | "64x64" | "48x48" | "32x32")
                    )
                })
                .and_then(|n| n.text())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();

            let entry = products
                .entry(sap.to_string())
                .or_insert_with(|| UniqueProduct {
                    sap_code: sap.to_string(),
                    display_name: display_name.clone(),
                    family: family.clone(),
                    categories: categories.clone(),
                    icon_url: icon_url.clone(),
                    channel: channel_name.clone(),
                    versions: BTreeMap::new(),
                });
            if entry.icon_url.is_empty() && !icon_url.is_empty() {
                entry.icon_url = icon_url.clone();
            }
            if entry.display_name == sap && display_name != sap {
                entry.display_name = display_name.clone();
            }

            for plat in prod
                .children()
                .find(|n| n.is_element() && n.tag_name().name() == "platforms")
                .map(|n| {
                    n.children()
                        .filter(|c| c.is_element() && c.tag_name().name() == "platform")
                        .filter(|c| c.attribute("id") == Some(platform))
                })
                .into_iter()
                .flatten()
            {
                for ls in plat
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "languageSet")
                {
                    if ls.attribute("packageType") != Some("hdPackage") {
                        continue;
                    }
                    let Some(build_guid) = ls.attribute("buildGuid") else { continue };
                    if build_guid.is_empty() {
                        continue;
                    }
                    let disabled = ls
                        .children()
                        .find(|n| n.is_element() && n.tag_name().name() == "availability")
                        .and_then(|a| text_of(a, "isVersionDisabled"))
                        .map(|s| s.eq_ignore_ascii_case("true"))
                        .unwrap_or(false);

                    let mut dependencies = Vec::new();
                    if let Some(dep_node) = ls
                        .children()
                        .find(|n| n.is_element() && n.tag_name().name() == "dependencies")
                    {
                        for d in dep_node
                            .children()
                            .filter(|n| n.is_element() && n.tag_name().name() == "dependency")
                        {
                            if let (Some(code), Some(ver)) = (
                                text_of(d, "sapCode"),
                                text_of(d, "baseVersion"),
                            ) {
                                dependencies.push(Dependency {
                                    sap_code: code.to_string(),
                                    version: ver.to_string(),
                                });
                            }
                        }
                    }

                    let mut locales = Vec::new();
                    if let Some(locale_node) = ls
                        .children()
                        .find(|n| n.is_element() && n.tag_name().name() == "locales")
                    {
                        for loc in locale_node
                            .children()
                            .filter(|n| n.is_element() && n.tag_name().name() == "locale")
                        {
                            let code = loc
                                .attribute("name")
                                .or_else(|| loc.attribute("id"))
                                .or_else(|| loc.text())
                                .unwrap_or("");
                            let code = normalize_language(code);
                            if !code.is_empty() && !locales.contains(&code) {
                                locales.push(code);
                            }
                        }
                    }

                    let info = VersionInfo {
                        version: version.to_string(),
                        build_guid: build_guid.to_string(),
                        base_version: ls.attribute("baseVersion").unwrap_or("").to_string(),
                        product_version: ls.attribute("productVersion").unwrap_or("").to_string(),
                        platform: platform.to_string(),
                        channel: channel_name.clone(),
                        disabled,
                        dependencies,
                        locales,
                        install_size: ls.attribute("installSize").unwrap_or("").to_string(),
                        icon_url: icon_url.clone(),
                    };
                    match entry.versions.get_mut(version) {
                        Some(existing) => {
                            for d in &info.dependencies {
                                if !existing.dependencies.iter().any(|x| x.sap_code == d.sap_code && x.version == d.version) {
                                    existing.dependencies.push(d.clone());
                                }
                            }
                            for loc in &info.locales {
                                if !existing.locales.contains(loc) {
                                    existing.locales.push(loc.clone());
                                }
                            }
                        }
                        None => {
                            entry.versions.insert(version.to_string(), info);
                        }
                    }
                }
            }
        }
        channel_counts.push((channel_name, count));
    }

    // 过滤掉没有可用 languageSet 的产品，避免卡片点开后没有版本
    products.retain(|_, p| !p.versions.is_empty());
    Ok(ParsedCatalog {
        products,
        cdn,
        channel_counts,
    })
}
