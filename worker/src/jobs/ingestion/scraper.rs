use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use rand::Rng;
use rand::seq::SliceRandom;
use reqwest::Client;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Ard arda gelen 429 sayacı: kaynak sunucu bizi hızlandırıyorsa
/// geri çekilmek için kullanılır (kibar tarama politikası).
static KYKYEMEK_COM_429_STREAK: AtomicU32 = AtomicU32::new(0);

/// IP-ban devre kesici (circuit breaker): kykyemek.com bizi banladığında
/// (HTTP 403 / ısrarcı 429 serisi) KYKYEMEK_COM_BAN_COOLDOWN_SECS boyunca o domaine
/// HİÇ bir istek atılmaz. Banlıyken ısrar etmek ban süresini uzatır.
/// Değer: cooldown bitiş anının Unix timestamp'i (0 = temiz).
static KYKYEMEK_COM_BANNED_UNTIL: AtomicU64 = AtomicU64::new(0);

fn ban_cooldown_secs() -> u64 {
    std::env::var("KYKYEMEK_COM_BAN_COOLDOWN_SECS")
        .or_else(|_| std::env::var("KYK_BAN_COOLDOWN_SECS"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6 * 60 * 60) // varsayılan: 6 saat
}

async fn trip_ban(reason: &str) {
    let until = chrono::Utc::now().timestamp().max(0) as u64 + ban_cooldown_secs();
    KYKYEMEK_COM_BANNED_UNTIL.store(until, Ordering::Relaxed);
    persist_ban_state(until);
    tracing::error!(
        "[KYKYEMEK.COM-BREAKER] Devre kesildi ({}). {} sn boyunca kykyemek.com'a istek atılmayacak; fallback kaynaklar çalışmaya devam eder.",
        reason,
        ban_cooldown_secs()
    );
    let alert_msg = format!(
        "[KYKYEMEK.COM-BREAKER] kykyemek.com erişimi engellendi ({}). Worker {} sn bekleyecek.",
        reason,
        ban_cooldown_secs()
    );
    let _ = shared::infra::alerting::AlertingService::send_webhook_alert(&alert_msg).await;
}

/// Kalıcı ban durumu dosyası.
///
/// Devre kesici durumu yalnızca süreç belleğinde tutulduğunda her yeniden başlatmada
/// sıfırlanır ve worker banlı olduğu hâlde yeniden istek atar. Bu da ban süresini
/// uzatır. Durum bu dosyada saklanır ve yeniden başlatmalara dayanır.
fn ban_state_path() -> String {
    std::env::var("KYKYEMEK_COM_BAN_STATE_FILE")
        .or_else(|_| std::env::var("KYK_BAN_STATE_FILE"))
        .unwrap_or_else(|_| "/app/cache/kykyemek_ban_until".to_string())
}

/// Kalıcı ban durumunu süreç başına bir kez yükler.
fn ensure_ban_state_loaded() {
    static LOADED: OnceLock<()> = OnceLock::new();
    LOADED.get_or_init(|| {
        let path = ban_state_path();
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => {
                // Geriye dönük uyumluluk: eski dosya adı varsa oradan yükle
                let fallback = "/app/cache/kyk_ban_until";
                match std::fs::read_to_string(fallback) {
                    Ok(s) => s,
                    Err(_) => return,
                }
            }
        };
        let Ok(until) = raw.trim().parse::<u64>() else {
            return;
        };
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        if until > now {
            KYKYEMEK_COM_BANNED_UNTIL.store(until, Ordering::Relaxed);
            tracing::warn!(
                "[KYKYEMEK.COM-BREAKER] Kalıcı durumdan ban yüklendi. Kalan bekleme: {} sn.",
                until - now
            );
        }
    });
}

/// Ban bitiş zamanını diske yazar (en iyi çaba).
fn persist_ban_state(until: u64) {
    let path = ban_state_path();
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, until.to_string());
}

pub fn is_banned() -> bool {
    ensure_ban_state_loaded();
    let until = KYKYEMEK_COM_BANNED_UNTIL.load(Ordering::Relaxed);
    until > 0 && (chrono::Utc::now().timestamp().max(0) as u64) < until
}

/// Devre kesici durumunu döner. Banlıysa kalan saniyeyi, değilse None döner.
pub fn get_ban_status() -> Option<u64> {
    ensure_ban_state_loaded();
    let until = KYKYEMEK_COM_BANNED_UNTIL.load(Ordering::Relaxed);
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    if until > now { Some(until - now) } else { None }
}

/// Devre kesiciyi manuel olarak sıfırlar.
pub fn reset_ban_status() {
    KYKYEMEK_COM_BANNED_UNTIL.store(0, Ordering::Relaxed);
    KYKYEMEK_COM_429_STREAK.store(0, Ordering::Relaxed);
    persist_ban_state(0);
    if let Some(pool) = KYKYEMEK_POOL.get() {
        pool.reset_bans();
    }
}

/// Farklı sağlayıcı formatlarındaki proxy adreslerini RFC standardına dönüştürür.
///
/// Desteklenen formatlar:
/// - `http://user:pass@host:port` (Standart RFC)
/// - `http://host:port:user:pass` veya `host:port:user:pass` (Sağlayıcı varsayılanı)
/// - `http://user:pass:host:port` veya `user:pass:host:port` (Ters format)
/// - `http://host:port` veya `host:port` (Kimlik doğrulamasız)
/// - Çevreleyen tırnak işaretleri (" veya ') otomatik temizlenir.
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if trimmed.is_empty() {
        return None;
    }

    let (scheme, rest) = if let Some((s, r)) = trimmed.split_once("://") {
        (s, r)
    } else {
        ("http", trimmed)
    };

    if rest.contains('@') {
        return Some(format!("{scheme}://{rest}"));
    }

    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() == 4 {
        if parts[1].parse::<u16>().is_ok() {
            let (host, port, user, pass) = (parts[0], parts[1], parts[2], parts[3]);
            return Some(format!("{scheme}://{user}:{pass}@{host}:{port}"));
        }
        if parts[3].parse::<u16>().is_ok() {
            let (user, pass, host, port) = (parts[0], parts[1], parts[2], parts[3]);
            return Some(format!("{scheme}://{user}:{pass}@{host}:{port}"));
        }
    }

    if parts.len() == 2 && parts[1].parse::<u16>().is_ok() {
        let (host, port) = (parts[0], parts[1]);
        return Some(format!("{scheme}://{host}:{port}"));
    }

    Some(format!("{scheme}://{rest}"))
}

/// Proxy URL'indeki kullanıcı ve şifre bilgilerini log güvenliği için maskeler.
pub fn mask_proxy_url(raw: &str) -> String {
    match raw.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('@') {
            Some((_creds, host_port)) => format!("{scheme}://***@{host_port}"),
            None => raw.to_string(),
        },
        None => raw.to_string(),
    }
}

/// Havuzdaki her bir proxy çıkışının izole durum kaydı.
#[derive(Debug, Clone)]
pub struct ProxyEntry {
    pub client: Client,
    pub endpoint_label: String,
    pub banned_until: std::sync::Arc<AtomicU64>,
}

/// Fisher-Yates karıştırmalı torba (Shuffle Bag / Random Bag).
///
/// Proxy indekslerini içeren bir deste oluşturur ve karıştırır. İstek geldikçe
/// torbadan teker teker çeker. Torbadaki tüm proxy'ler birer kez kullanıldığında
/// torbayı yeniden doldurur, Fisher-Yates algoritmasıyla karıştırır ve döngüyü sürdürür.
/// Bu sayede ardışık isteklerde aynı proxy tekrar seçilmez ve deterministik bir sıra (0, 1, 2...)
/// yerine kestirilemez, adil bir permütasyon örüntüsü elde edilir.
#[derive(Debug)]
pub struct ShuffleBag {
    deck: Vec<usize>,
    cursor: usize,
}

impl ShuffleBag {
    pub fn new(size: usize) -> Self {
        let mut bag = Self {
            deck: (0..size).collect(),
            cursor: size,
        };
        bag.shuffle_deck();
        bag
    }

    pub fn shuffle_deck(&mut self) {
        let mut rng = rand::thread_rng();
        self.deck.shuffle(&mut rng);
        self.cursor = 0;
    }

    /// Torbadan sıradaki banlanmamış proxy indeksini çeker.
    /// Torba tükendiğinde havuzu yeniden doldurup karıştırır.
    pub fn draw_next(&mut self, entries: &[ProxyEntry], now: u64) -> Option<usize> {
        let total = entries.len();
        if total == 0 {
            return None;
        }

        let any_alive = entries
            .iter()
            .any(|e| now >= e.banned_until.load(Ordering::Relaxed));
        if !any_alive {
            return None;
        }

        for _ in 0..2 {
            while self.cursor < self.deck.len() {
                let idx = self.deck[self.cursor];
                self.cursor += 1;

                if idx < total {
                    let banned_until = entries[idx].banned_until.load(Ordering::Relaxed);
                    if now >= banned_until {
                        return Some(idx);
                    }
                }
            }

            self.deck = (0..total).collect();
            self.shuffle_deck();
        }

        None
    }
}

/// Kykyemek.com için istemci havuzu (Doğrudan veya Proxy Havuzu).
#[derive(Debug, Clone)]
pub enum KykYemekClientPool {
    /// KYKYEMEK_PROXY_TOOL boşsa: Mevcut doğrudan bağlantı (sıfır ek yük)
    Direct(Client),
    /// KYKYEMEK_PROXY_TOOL tanımlıysa: İzole çerez hazneli bağımsız proxy istemcileri
    Proxied {
        entries: Vec<ProxyEntry>,
        bag: std::sync::Arc<Mutex<ShuffleBag>>,
    },
}

/// Tarama turunda oturum açılan ve menü isteklerini yürüten aktif istemci.
#[derive(Debug, Clone)]
pub struct ActiveKykSession {
    pub client: Client,
    pub endpoint_label: String,
    pub proxy_idx: Option<usize>,
    pub token: Option<String>,
}

impl KykYemekClientPool {
    pub fn new(proxy_config: Option<&str>, default_client: Client) -> Self {
        let raw_proxies = proxy_config.unwrap_or_default();
        let proxy_list: Vec<String> = raw_proxies
            .split([',', '\n', '\r', ';'])
            .filter_map(normalize_proxy_url)
            .collect();

        if proxy_list.is_empty() {
            tracing::info!(
                "[KYKYEMEK.COM-POOL] Proxy yapılandırması (KYKYEMEK_PROXY_TOOL) bulunamadı. Doğrudan bağlantı modu aktif."
            );
            return Self::Direct(default_client);
        }

        let mut entries = Vec::new();
        for norm in &proxy_list {
            let masked = mask_proxy_url(norm);
            match reqwest::Proxy::all(norm) {
                Ok(proxy) => {
                    match Client::builder()
                        .proxy(proxy)
                        .cookie_store(true)
                        .timeout(std::time::Duration::from_secs(30))
                        .build()
                    {
                        Ok(c) => {
                            tracing::info!("[KYKYEMEK.COM-POOL] Proxy yüklendi: {}", masked);
                            entries.push(ProxyEntry {
                                client: c,
                                endpoint_label: masked,
                                banned_until: std::sync::Arc::new(AtomicU64::new(0)),
                            });
                        }
                        Err(e) => {
                            tracing::error!(
                                "[KYKYEMEK.COM-POOL] Proxy istemcisi oluşturulamadı ({}): {:?}",
                                masked,
                                e
                            );
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(
                        "[KYKYEMEK.COM-POOL] Geçersiz proxy URL'i ({}): {:?}",
                        masked,
                        e
                    );
                }
            }
        }

        if entries.is_empty() {
            tracing::warn!(
                "[KYKYEMEK.COM-POOL] Hiçbir geçerli proxy oluşturulamadı, doğrudan bağlantıya dönülüyor."
            );
            Self::Direct(default_client)
        } else {
            tracing::info!(
                "[KYKYEMEK.COM-POOL] Proxy havuzu hazır: {} adet aktif proxy.",
                entries.len()
            );
            let bag = ShuffleBag::new(entries.len());
            Self::Proxied {
                entries,
                bag: std::sync::Arc::new(Mutex::new(bag)),
            }
        }
    }

    pub fn from_env(default_client: Client) -> Self {
        let raw_proxies = std::env::var("KYKYEMEK_PROXY_TOOL")
            .or_else(|_| std::env::var("KYKYEMEK_COM_PROXY_POOL"))
            .or_else(|_| std::env::var("KYK_PROXY_POOL"))
            .ok();
        Self::new(raw_proxies.as_deref(), default_client)
    }

    pub fn acquire_session(&self) -> Option<ActiveKykSession> {
        match self {
            Self::Direct(client) => {
                if is_banned() {
                    return None;
                }
                Some(ActiveKykSession {
                    client: client.clone(),
                    endpoint_label: "direct".to_string(),
                    proxy_idx: None,
                    token: None,
                })
            }
            Self::Proxied { entries, bag } => {
                let now = chrono::Utc::now().timestamp().max(0) as u64;
                let mut guard = bag.lock().unwrap();
                guard.draw_next(entries, now).map(|idx| ActiveKykSession {
                    client: entries[idx].client.clone(),
                    endpoint_label: entries[idx].endpoint_label.clone(),
                    proxy_idx: Some(idx),
                    token: None,
                })
            }
        }
    }

    pub async fn trip_session_ban(&self, session: &ActiveKykSession, reason: &str) {
        match self {
            Self::Direct(_) => {
                trip_ban(reason).await;
            }
            Self::Proxied { entries, .. } => {
                if let Some(idx) = session.proxy_idx {
                    if idx < entries.len() {
                        let until =
                            chrono::Utc::now().timestamp().max(0) as u64 + ban_cooldown_secs();
                        entries[idx].banned_until.store(until, Ordering::Relaxed);
                        tracing::warn!(
                            "[KYKYEMEK.COM-BREAKER] Proxy {} engellendi ({}). {} sn karantinaya alındı.",
                            session.endpoint_label,
                            reason,
                            ban_cooldown_secs()
                        );

                        let now = chrono::Utc::now().timestamp().max(0) as u64;
                        let all_banned = entries
                            .iter()
                            .all(|e| e.banned_until.load(Ordering::Relaxed) > now);
                        if all_banned {
                            trip_ban(&format!("Havuzdaki tüm proxy'ler tükendi ({})", reason))
                                .await;
                        }
                    }
                } else {
                    trip_ban(reason).await;
                }
            }
        }
    }

    pub fn reset_bans(&self) {
        if let Self::Proxied { entries, bag } = self {
            for entry in entries {
                entry.banned_until.store(0, Ordering::Relaxed);
            }
            if let Ok(mut guard) = bag.lock() {
                guard.shuffle_deck();
            }
        }
    }
}

static KYKYEMEK_POOL: OnceLock<KykYemekClientPool> = OnceLock::new();

pub fn get_kykyemek_pool(default_client: &Client) -> &'static KykYemekClientPool {
    KYKYEMEK_POOL.get_or_init(|| KykYemekClientPool::from_env(default_client.clone()))
}

/// Chrome 144 (LTS) User-Agent. Tek noktadan yönetilir.
pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/144.0.0.0 Safari/537.36";
pub const SEC_CH_UA: &str =
    "\"Not(A:Brand\";v=\"8\", \"Chromium\";v=\"144\", \"Google Chrome\";v=\"144\"";

/// Chrome 144 (LTS) XHR/fetch isteklerinde gönderdiği Client Hints +
/// Fetch Metadata başlık seti. Sadece User-Agent taklidi yetmez; bu
/// başlıklar eksikse sunucu tarafı "kütüphane" kokusunu alır.
pub fn with_xhr_headers(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req.header("User-Agent", BROWSER_UA)
        .header("sec-ch-ua", SEC_CH_UA)
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"Windows\"")
        .header("sec-fetch-dest", "empty")
        .header("sec-fetch-mode", "cors")
        .header("sec-fetch-site", "same-origin")
        .header("Accept-Language", "tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7")
}

/// kykyemek.com için asgari istek aralığı (ms). Varsayılan 1000 ms.
fn min_request_interval_ms() -> u64 {
    std::env::var("KYKYEMEK_COM_MIN_REQUEST_INTERVAL_MS")
        .or_else(|_| std::env::var("KYK_MIN_REQUEST_INTERVAL_MS"))
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(1000)
}

/// Tüm kykyemek isteklerini tek noktadan kibar aralığa oturtan hız sınırlayıcı.
static KYKYEMEK_COM_THROTTLE: OnceLock<tokio::sync::Mutex<Option<tokio::time::Instant>>> =
    OnceLock::new();

pub async fn throttle_kykyemek() {
    let interval = std::time::Duration::from_millis(min_request_interval_ms());
    let gate = KYKYEMEK_COM_THROTTLE.get_or_init(|| tokio::sync::Mutex::new(None));
    let mut guard = gate.lock().await;
    if let Some(last) = *guard {
        let elapsed = last.elapsed();
        if elapsed < interval {
            tokio::time::sleep(interval - elapsed).await;
        }
    }
    *guard = Some(tokio::time::Instant::now());
}

/// Bu tarama turunda yapılan dinamik Al Götür (fastmenu) istek sayısı.
/// Tur başına üst sınırla toplu istek (burst) engellenir.
static FASTMENU_FETCHED_THIS_CYCLE: AtomicUsize = AtomicUsize::new(0);

/// Tur başına en fazla dinamik Al Götür isteği. `KYKYEMEK_COM_FASTMENU_MAX_PER_CYCLE` ile ayarlanır.
fn fastmenu_max_per_cycle() -> usize {
    std::env::var("KYKYEMEK_COM_FASTMENU_MAX_PER_CYCLE")
        .or_else(|_| std::env::var("KYK_FASTMENU_MAX_PER_CYCLE"))
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(3)
}

use crate::sources::kykyemek::parse_kykyemek_html;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
pub use shared::domain::ingest::publisher::{
    DishSlotKey, check_dish_consensus, delete_out_of_scope_menus, get_or_create_dish_alias,
    sanitize_dish_name, take_inserted_menus, upsert_menu,
};
use shared::entities::{
    cities,
    sea_orm_active_enums::{MealTypeEnum, MenuStatusEnum},
};

async fn sleep_cancelable(ms: u64, shutdown_rx: &mut tokio::sync::watch::Receiver<bool>) -> bool {
    if *shutdown_rx.borrow() {
        return true;
    }
    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_millis(ms)) => false,
        _ = shutdown_rx.changed() => true,
    }
}

pub fn extract_cities_from_kykyemek_html(html: &str) -> Vec<String> {
    static FALLBACK_CITIES: &[&str] = &[
        "ankara",
        "antalya",
        "canakkale",
        "erzurum",
        "eskisehir",
        "gaziantep",
        "isparta",
        "istanbul",
        "izmir",
        "kahramanmaras",
        "karabuk",
        "kirklareli",
        "konya",
        "sakarya",
        "sivas",
        "trabzon",
    ];

    if html.is_empty() {
        return FALLBACK_CITIES.iter().map(|s| s.to_string()).collect();
    }

    let document = scraper::Html::parse_document(html);
    let select_sel = match scraper::Selector::parse("select#navbarDropdown option") {
        Ok(s) => s,
        Err(_) => return FALLBACK_CITIES.iter().map(|s| s.to_string()).collect(),
    };

    let mut discovered: Vec<String> = Vec::new();
    for opt in document.select(&select_sel) {
        let text = opt.text().collect::<String>().trim().to_string();
        if text.is_empty() {
            continue;
        }
        let slug = text
            .replace(['İ', 'I', 'ı'], "i")
            .replace(['Ş', 'ş'], "s")
            .replace(['Ğ', 'ğ'], "g")
            .replace(['Ü', 'ü'], "u")
            .replace(['Ö', 'ö'], "o")
            .replace(['Ç', 'ç'], "c")
            .to_lowercase()
            .replace(' ', "-");
        if !slug.is_empty() && !discovered.contains(&slug) {
            discovered.push(slug);
        }
    }

    if discovered.is_empty() {
        FALLBACK_CITIES.iter().map(|s| s.to_string()).collect()
    } else {
        discovered
    }
}

/// Slug değerini (örn: "ankara", "kahramanmaras") kykyemek.com'un ASP.NET uç noktasının
/// beklediği orijinal şehir parametresine (örn: "Ankara", "Kahramanmaraş") dönüştürür.
pub fn slug_to_kykyemek_city_param(slug: &str) -> &str {
    match slug {
        "adana" => "Adana",
        "adiyaman" => "Adıyaman",
        "afyonkarahisar" | "afyon" => "Afyonkarahisar",
        "agri" => "Ağrı",
        "aksaray" => "Aksaray",
        "amasya" => "Amasya",
        "ankara" => "Ankara",
        "antalya" => "Antalya",
        "ardahan" => "Ardahan",
        "artvin" => "Artvin",
        "aydin" => "Aydın",
        "balikesir" => "Balıkesir",
        "bartin" => "Bartın",
        "batman" => "Batman",
        "bayburt" => "Bayburt",
        "bilecik" => "Bilecik",
        "bingol" => "Bingöl",
        "bitlis" => "Bitlis",
        "bolu" => "Bolu",
        "burdur" => "Burdur",
        "bursa" => "Bursa",
        "canakkale" => "Çanakkale",
        "cankiri" => "Çankırı",
        "corum" => "Çorum",
        "denizli" => "Denizli",
        "diyarbakir" => "Diyarbakır",
        "duzce" => "Düzce",
        "edirne" => "Edirne",
        "elazig" => "Elazığ",
        "erzincan" => "Erzincan",
        "erzurum" => "Erzurum",
        "eskisehir" => "Eskişehir",
        "gaziantep" | "antep" => "Gaziantep",
        "giresun" => "Giresun",
        "gumushane" => "Gümüşhane",
        "hakkari" => "Hakkari",
        "hatay" | "antakya" => "Hatay",
        "igdir" => "Iğdır",
        "isparta" => "Isparta",
        "istanbul" => "İstanbul",
        "izmir" => "İzmir",
        "kahramanmaras" | "maras" => "Kahramanmaraş",
        "karabuk" => "Karabük",
        "karaman" => "Karaman",
        "kars" => "Kars",
        "kastamonu" => "Kastamonu",
        "kayseri" => "Kayseri",
        "kirikkale" => "Kırıkkale",
        "kirklareli" => "Kırklareli",
        "kirsehir" => "Kırşehir",
        "kilis" => "Kilis",
        "kocaeli" | "izmit" => "Kocaeli",
        "konya" => "Konya",
        "kutahya" => "Kütahya",
        "malatya" => "Malatya",
        "manisa" => "Manisa",
        "mardin" => "Mardin",
        "mersin" | "icel" => "Mersin",
        "mugla" => "Muğla",
        "mus" => "Muş",
        "nevsehir" => "Nevşehir",
        "nigde" => "Niğde",
        "ordu" => "Ordu",
        "osmaniye" => "Osmaniye",
        "rize" => "Rize",
        "sakarya" | "adapazari" => "Sakarya",
        "samsun" => "Samsun",
        "siirt" => "Siirt",
        "sinop" => "Sinop",
        "sivas" => "Sivas",
        "sanliurfa" | "urfa" => "Şanlıurfa",
        "sirnak" => "Şırnak",
        "tekirdag" => "Tekirdağ",
        "tokat" => "Tokat",
        "trabzon" => "Trabzon",
        "tunceli" | "dersim" => "Tunceli",
        "usak" => "Uşak",
        "van" => "Van",
        "yalova" => "Yalova",
        "yozgat" => "Yozgat",
        "zonguldak" => "Zonguldak",
        other => other,
    }
}

pub fn extract_token_from_html(html: &str) -> Result<String> {
    static TOKEN_REGEX: OnceLock<regex::Regex> = OnceLock::new();
    let re = TOKEN_REGEX.get_or_init(|| {
        regex::Regex::new(r#"name=["']__RequestVerificationToken["'][^>]*?value=["']([^"']+)["']"#)
            .unwrap()
    });

    if let Some(caps) = re.captures(html) {
        return Ok(caps[1].to_string());
    }

    static TOKEN_FALLBACK: OnceLock<regex::Regex> = OnceLock::new();
    let re_fb = TOKEN_FALLBACK.get_or_init(|| {
        regex::Regex::new(r#"value=["']([^"']+)["'][^>]*?name=["']__RequestVerificationToken["']"#)
            .unwrap()
    });
    if let Some(caps) = re_fb.captures(html) {
        return Ok(caps[1].to_string());
    }

    static TOKEN_JS_FALLBACK: OnceLock<regex::Regex> = OnceLock::new();
    let re_js = TOKEN_JS_FALLBACK.get_or_init(|| {
        regex::Regex::new(r#"__RequestVerificationToken["']?\s*[:=]\s*["']([^"']+)["']"#).unwrap()
    });
    if let Some(caps) = re_js.captures(html) {
        return Ok(caps[1].to_string());
    }

    static TOKEN_META_FALLBACK: OnceLock<regex::Regex> = OnceLock::new();
    let re_meta = TOKEN_META_FALLBACK.get_or_init(|| {
        regex::Regex::new(
            r#"<meta[^>]*?name=["']request-verification-token["'][^>]*?content=["']([^"']+)["']"#,
        )
        .unwrap()
    });
    if let Some(caps) = re_meta.captures(html) {
        return Ok(caps[1].to_string());
    }

    anyhow::bail!("__RequestVerificationToken HTML içinde bulunamadı")
}

pub async fn fetch_kykyemek_session(client: &Client) -> Result<(String, Vec<String>)> {
    throttle_kykyemek().await;
    let res = client.get("https://kykyemek.com/")
        .header("User-Agent", BROWSER_UA)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7")
        .header("sec-ch-ua", SEC_CH_UA)
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"Windows\"")
        .header("sec-fetch-dest", "document")
        .header("sec-fetch-mode", "navigate")
        .header("sec-fetch-site", "none")
        .header("sec-fetch-user", "?1")
        .header("Upgrade-Insecure-Requests", "1")
        .header("Accept-Language", "tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7")
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        let text_preview = res.text().await.unwrap_or_default();
        let preview: String = text_preview.chars().take(200).collect();
        anyhow::bail!("kykyemek.com oturum isteği başarısız oldu (HTTP {status}): {preview}");
    }
    let html = res.text().await?;

    let token = extract_token_from_html(&html).unwrap_or_default();
    let cities = extract_cities_from_kykyemek_html(&html);
    tracing::info!(
        "[KYKYEMEK.COM-DISCOVERY] Oturum açıldı. Kykyemek üzerinde dinamik olarak {} aktif şehir tespit edildi.",
        cities.len()
    );

    Ok((token, cities))
}

pub use fetch_kykyemek_session as fetch_kyk_session;

pub async fn fetch_antiforgery_token(client: &Client) -> Result<String> {
    fetch_kykyemek_session(client).await.map(|(t, _)| t)
}

pub async fn scrape_today_menus(
    db: &DatabaseConnection,
    client: &Client,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<usize> {
    let pool = get_kykyemek_pool(client);
    let mut session = match pool.acquire_session() {
        Some(s) => s,
        None => {
            tracing::warn!(
                "[KYKYEMEK.COM-BREAKER] Cooldown aktif veya kullanılabilir proxy yok - bülten taraması bu tur atlanıyor."
            );
            return Ok(0);
        }
    };

    let mut active_slugs = match fetch_kykyemek_session(&session.client).await {
        Ok((tok, slugs)) => {
            session.token = (!tok.is_empty()).then_some(tok);
            slugs
        }
        Err(e) => {
            let err_str = e.to_string();
            if err_str.contains("HTTP 403") || err_str.contains("HTTP 429") {
                pool.trip_session_ban(&session, &format!("token alımı: {}", err_str))
                    .await;
                return Ok(0);
            }
            tracing::warn!(
                "[KYKYEMEK.COM-SESSION] Oturum başlatılamadı ({}): {:?}. Düz istek deneniyor.",
                session.endpoint_label,
                e
            );
            extract_cities_from_kykyemek_html("")
        }
    };

    {
        use rand::seq::SliceRandom;
        active_slugs.shuffle(&mut rand::thread_rng());
    }

    // Bu turda yapılan dinamik Al Götür isteklerini sıfırla (tur başına üst sınır).
    FASTMENU_FETCHED_THIS_CYCLE.store(0, Ordering::Relaxed);

    let mut total_saved = 0;

    for slug in active_slugs {
        if *shutdown_rx.borrow() || is_banned() {
            break;
        }

        let city_opt = cities::Entity::find()
            .filter(cities::Column::Slug.eq(&slug))
            .one(db)
            .await?;

        let city = match city_opt {
            Some(c) => c,
            None => continue,
        };

        tracing::info!(
            "[KYKYEMEK.COM-BULLETIN] Şehir için aylık bülten çekiliyor: {} (çıkış: {})...",
            city.name,
            session.endpoint_label
        );

        // Ayın ilk 2 gününde bir önceki ayın menülerini de çekerek ay geçişlerindeki boşlukları doldur
        let shifts: Vec<&str> = if chrono::Utc::now().date_naive().day() <= 2 {
            vec!["-1", "0"]
        } else {
            vec!["0"]
        };

        for shift in &shifts {
            // 1. Kahvaltı Bülteni
            match fetch_and_save(
                db,
                pool,
                &mut session,
                &city,
                "breakfast",
                MealTypeEnum::Breakfast,
                shift,
                &mut shutdown_rx,
            )
            .await
            {
                Ok(Some(count)) => total_saved += count,
                Ok(None) => return Ok(total_saved),
                Err(e) => {
                    tracing::warn!(city = %city.slug, meal = "breakfast", shift = %shift, "Kahvaltı bülteni alınamadı: {:?}", e);
                    let err_str = e.to_string();
                    if err_str.contains("HTTP 403") || err_str.contains("ban") {
                        if let Some(mut new_s) = pool.acquire_session() {
                            tracing::info!(
                                "[KYKYEMEK.COM-FAILOVER] Oturum devredildi: {} -> {}",
                                session.endpoint_label,
                                new_s.endpoint_label
                            );
                            if let Ok((tok, _)) = fetch_kykyemek_session(&new_s.client).await {
                                new_s.token = (!tok.is_empty()).then_some(tok);
                            }
                            session = new_s;
                        } else {
                            tracing::warn!(
                                "[KYKYEMEK.COM-BREAKER] Havuzdaki tüm oturumlar tükendi. Bülten taraması durduruluyor."
                            );
                            return Ok(total_saved);
                        }
                    }
                }
            }

            // Kibar gecikme (3.5 - 6.5s)
            let delay_ms = rand::thread_rng().gen_range(3500..=6500);
            if sleep_cancelable(delay_ms, &mut shutdown_rx).await {
                return Ok(total_saved);
            }

            // 2. Akşam Yemeği Bülteni
            match fetch_and_save(
                db,
                pool,
                &mut session,
                &city,
                "dinner",
                MealTypeEnum::Dinner,
                shift,
                &mut shutdown_rx,
            )
            .await
            {
                Ok(Some(count)) => total_saved += count,
                Ok(None) => return Ok(total_saved),
                Err(e) => {
                    tracing::warn!(city = %city.slug, meal = "dinner", shift = %shift, "Akşam yemeği bülteni alınamadı: {:?}", e);
                    let err_str = e.to_string();
                    if err_str.contains("HTTP 403") || err_str.contains("ban") {
                        if let Some(mut new_s) = pool.acquire_session() {
                            tracing::info!(
                                "[KYKYEMEK.COM-FAILOVER] Oturum devredildi: {} -> {}",
                                session.endpoint_label,
                                new_s.endpoint_label
                            );
                            if let Ok((tok, _)) = fetch_kykyemek_session(&new_s.client).await {
                                new_s.token = (!tok.is_empty()).then_some(tok);
                            }
                            session = new_s;
                        } else {
                            tracing::warn!(
                                "[KYKYEMEK.COM-BREAKER] Havuzdaki tüm oturumlar tükendi. Bülten taraması durduruluyor."
                            );
                            return Ok(total_saved);
                        }
                    }
                }
            }

            // Kibar gecikme (3.5 - 6.5s)
            let delay_ms = rand::thread_rng().gen_range(3500..=6500);
            if sleep_cancelable(delay_ms, &mut shutdown_rx).await {
                return Ok(total_saved);
            }
        }
    }

    tracing::info!(
        "[KYKYEMEK.COM-BULLETIN] Kykyemek aylık bülten taraması tamamlandı: {} menü güncellendi.",
        total_saved
    );
    Ok(total_saved)
}

pub async fn run_kykyemek_scraper(
    db: &DatabaseConnection,
    client: &Client,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    let mut total_fetched = 0;

    let kykyemek_enabled: bool = std::env::var("WORKER_ENABLE_KYKYEMEK_SCRAPER")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);

    if kykyemek_enabled {
        // 1. Önce günün menülerini (aktif 16 ilin tüm ayın günlerini) hızlıca çek ve kaydet
        if let Ok(today_count) = scrape_today_menus(db, client, shutdown_rx.clone()).await {
            tracing::info!("Canlı günün menülerinden {} kayıt işlendi.", today_count);
            total_fetched += today_count;
        }
    } else {
        tracing::info!(
            "[KYKYEMEK.COM-SCRAPER] Kykyemek bülten taraması devre dışı (WORKER_ENABLE_KYKYEMEK_SCRAPER=false). Yalnızca fallback ve gap-fill yürütülüyor."
        );
    }

    // 1.5. Fallback zinciri: kykyemek'te eksik kalan şehir/günleri alternatif
    // kaynaklardan (kykmenum.com > yurtmenu.net > kykmenu.com.tr) doldur.
    // Sadece DB'de kayıt olmayan kombinasyonlar için istek atar.
    match crate::jobs::ingestion::fallback_scraper::run_fallback_scrape(
        db,
        client,
        shutdown_rx.clone(),
    )
    .await
    {
        Ok(fallback_count) => {
            if fallback_count > 0 {
                tracing::info!(
                    "Fallback kaynaklardan {} eksik menü dolduruldu.",
                    fallback_count
                );
            }
            total_fetched += fallback_count;
        }
        Err(e) => tracing::error!("[FALLBACK] Alternatif kaynak taramasında hata: {:?}", e),
    }

    // 1.6. Gecmis ay bosluk doldurma: kykyemek yalnizca son 2 ayi servis
    // ettigi icin daha eski bosluklar acik kaynaklardan (yurtmenu.net +
    // kykmenum.com) doldurulur. FALLBACK_HISTORY_MONTHS ile ayarlanir (0=kapali).
    let hist_months: u32 = std::env::var("FALLBACK_HISTORY_MONTHS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    if hist_months > 0 {
        match crate::jobs::ingestion::fallback_scraper::run_historical_gap_fill(
            db,
            client,
            shutdown_rx.clone(),
            hist_months,
        )
        .await
        {
            Ok(hist_count) => {
                if hist_count > 0 {
                    tracing::info!("Gecmis ay bosluklarindan {} menü dolduruldu.", hist_count);
                }
                total_fetched += hist_count;
            }
            Err(e) => tracing::error!("[HISTORY] Gecmis ay taramasında hata: {:?}", e),
        }
    }

    // Bu turda yeni eklenen menülerin şehirlerini arama motoru dizinlemesi için IndexNow'a bildir.
    // INDEXNOW_KEY atanmamışsa işlem yapmaz; hata durumunda yalnızca warn loglanır.
    // Yalnızca kanonik /{sehir} hub URL'leri gönderilir (yönlendirme URL'leri veya
    // ikincil /menu/{id} gönderilmez).
    if let Some(config) = crate::jobs::engagement::indexnow::IndexNowConfig::from_env() {
        crate::jobs::engagement::indexnow::ping_new_day_urls(db, client, &config).await;
    }

    tracing::info!(
        "Kykyemek tarama döngüsü tamamlandı. Toplam {} menü işlendi.",
        total_fetched
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn fetch_and_save(
    db: &DatabaseConnection,
    pool: &KykYemekClientPool,
    session: &mut ActiveKykSession,
    city: &cities::Model,
    kyk_meal_type: &str,
    meal_type_enum: MealTypeEnum,
    month_shift: &str,
    shutdown_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<Option<usize>> {
    let is_dinner = if kyk_meal_type == "dinner" {
        "true"
    } else {
        "false"
    };
    let city_param = slug_to_kykyemek_city_param(&city.slug);
    let url = format!("https://kykyemek.com/Menu/GetDailyMenu/{}", city_param);

    let mut attempt = 0;
    let max_retries = 3;
    let mut response = None;

    while attempt <= max_retries {
        if *shutdown_rx.borrow() {
            return Ok(None);
        }

        let mut req = with_xhr_headers(session.client.get(&url).query(&[
            ("city", city_param),
            ("mealType", is_dinner),
            ("monthShift", month_shift),
            ("hidePast", "false"),
        ]))
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("Referer", "https://kykyemek.com/")
        .timeout(std::time::Duration::from_secs(30));

        if let Some(ref token) = session.token {
            req = req
                .header("RequestVerificationToken", token.as_str())
                .header("__RequestVerificationToken", token.as_str());
        }

        throttle_kykyemek().await;
        match req.send().await {
            Ok(res) => {
                let status = res.status();
                if status.is_success() {
                    KYKYEMEK_COM_429_STREAK.store(0, Ordering::Relaxed);
                    response = Some(res);
                    break;
                } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    // 429: kaynak bizi hızlandırıyor. Kibarca geri çekil,
                    // üst üste binen 429'larda bekleme süresini katla.
                    let streak = KYKYEMEK_COM_429_STREAK.fetch_add(1, Ordering::Relaxed) + 1;
                    let wait_secs = 30u64.saturating_mul(u64::from(streak)).min(180);
                    tracing::warn!(
                        "HTTP 429 (hız sınırı) {} - {} için {}sn bekleniyor (deneme {}/{}) [{}]",
                        streak,
                        city.name,
                        wait_secs,
                        attempt + 1,
                        max_retries,
                        session.endpoint_label
                    );
                    if streak >= 3 {
                        pool.trip_session_ban(
                            session,
                            &format!("Israrcı HTTP 429 - {} ({})", city.name, kyk_meal_type),
                        )
                        .await;
                        return Ok(None);
                    }
                    if sleep_cancelable(wait_secs * 1000, shutdown_rx).await {
                        return Ok(None);
                    }
                } else if status == reqwest::StatusCode::FORBIDDEN {
                    // 403: büyük olasılıkla IP ban. Retry ile ısrar etme, devreyi kes.
                    pool.trip_session_ban(
                        session,
                        &format!("HTTP 403 - {} ({}) [ana tarama]", city.name, kyk_meal_type),
                    )
                    .await;
                    anyhow::bail!(
                        "kykyemek.com IP ban şüphesi (HTTP 403): {} ({}) [{}]",
                        city.name,
                        kyk_meal_type,
                        session.endpoint_label
                    );
                } else if status == reqwest::StatusCode::UNAUTHORIZED {
                    tracing::warn!("HTTP 401 (Yetkisiz), yeni oturum token'ı alınıyor...");
                    if let Ok((new_token, _)) = fetch_kykyemek_session(&session.client).await {
                        session.token = (!new_token.is_empty()).then_some(new_token);
                    }
                } else {
                    tracing::warn!(
                        "HTTP durum kodu hatası: {}, Deneme: {}",
                        status,
                        attempt + 1
                    );
                }
            }
            Err(e) => {
                tracing::warn!("İstek hatası: {:?}, Deneme: {}", e, attempt + 1);
            }
        }

        attempt += 1;
        if attempt <= max_retries {
            let backoff_secs = 1 << (attempt - 1); // 1s, 2s, 4s
            tracing::info!("Yeniden deneniyor (Bekleme: {}s)...", backoff_secs);
            if sleep_cancelable(backoff_secs * 1000, shutdown_rx).await {
                return Ok(None);
            }
        }
    }

    let res = match response {
        Some(r) => r,
        None => {
            let alert_msg = format!(
                "Kykyemek sunucu hatası: {} (öğün: {}) için maksimum deneme sayısına ulaşıldı.",
                city.name, kyk_meal_type
            );
            let _ = shared::infra::alerting::AlertingService::send_webhook_alert(&alert_msg).await;
            anyhow::bail!(alert_msg);
        }
    };
    let body_text = res.text().await?;

    let html_content = if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&body_text) {
        json_val
            .get("html")
            .and_then(|h| h.as_str())
            .unwrap_or(&body_text)
            .to_string()
    } else {
        body_text
    };

    if !html_content.contains("cardStyle")
        && !html_content.contains("card-body")
        && !html_content.contains("Menü bulunamadı")
        && !html_content.contains("bulunamadı")
        && html_content.len() > 100
    {
        let sample: String = html_content
            .chars()
            .take(200)
            .collect::<String>()
            .replace('\n', " ")
            .replace('\r', "");
        let alert_msg = format!(
            "KYK HTML şablon anomalisi algılandı! Şehir: {}, Öğün: {}, Shift: {}. Dönen içerik `.cardStyle` içermiyor. Kesit: `{}`",
            city.name,
            kyk_meal_type,
            month_shift,
            sample.trim()
        );
        tracing::warn!("{}", alert_msg);
        let _ = shared::infra::alerting::AlertingService::send_webhook_alert(&alert_msg).await;
    }

    // Dinamik Al Götür (Takeaway) Ön-Yükleme ve Önbellekleme:
    // Kartlardaki tüm data-fastmenus UUID'lerini topla; henüz önbellekte (RAM veya disk) olmayanları
    // /Menu/GetFastMenuFoods üzerinden tek seferlik çekip parse_fast_menu_foods_html ile önbelleğe yaz.
    // std::sync::RwLock kilitleri get_cached_fastmenu / insert_cached_fastmenu içinde nanosaniyelik açılıp
    // kapandığından, await çağrısı sırasında elde hiçbir kilit tutulmaz (Send trait & thread starvation koruması).
    let fastmenu_items = crate::sources::kykyemek::extract_fastmenu_items(&html_content);
    let max_per_cycle = fastmenu_max_per_cycle();
    for (fast_id, fast_name) in fastmenu_items {
        if *shutdown_rx.borrow() || is_banned() {
            break;
        }
        // Önbellekte varsa (RAM veya diskteki takeaway_cache.json dosyasında) KESİNLİKLE İSTEK ATMA!
        if crate::quality::takeaway::get_cached_fastmenu(&fast_id).is_some() {
            continue;
        }
        if FASTMENU_FETCHED_THIS_CYCLE.load(Ordering::Relaxed) >= max_per_cycle {
            tracing::info!(
                "[TAKEAWAY] Tur başına Al Götür istek sınırına ulaşıldı ({}); kalan paketler sonraki turlara bırakıldı.",
                max_per_cycle
            );
            break;
        }
        FASTMENU_FETCHED_THIS_CYCLE.fetch_add(1, Ordering::Relaxed);

        let fast_url = "https://kykyemek.com/Menu/GetFastMenuFoods";
        let mut req = with_xhr_headers(
            session
                .client
                .get(fast_url)
                .query(&[("id", fast_id.as_str())]),
        )
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Referer", "https://kykyemek.com/")
        .header("Origin", "https://kykyemek.com")
        .header("Accept", "text/html, */*; q=0.01")
        .timeout(std::time::Duration::from_secs(15));

        if let Some(ref token) = session.token {
            req = req
                .header("RequestVerificationToken", token.as_str())
                .header("__RequestVerificationToken", token.as_str());
        }

        throttle_kykyemek().await;
        match req.send().await {
            Ok(res) => {
                let status = res.status();
                if status.is_success() {
                    if let Ok(foods_html) = res.text().await {
                        let slots =
                            crate::quality::takeaway::parse_fast_menu_foods_html(&foods_html);
                        if !slots.is_empty() {
                            tracing::info!(
                                "[TAKEAWAY] Dinamik Al Götür menüsü başarıyla çekildi ve JSON'a işlendi: {} (id: {}, {} slot)",
                                fast_name,
                                fast_id,
                                slots.len()
                            );
                            crate::quality::takeaway::insert_cached_fastmenu(
                                fast_id,
                                Some(fast_name.clone()),
                                slots,
                            );
                        }
                    }
                } else if status == reqwest::StatusCode::FORBIDDEN {
                    // FAIL-FAST: 403 alındığında inat etme! Kalan paketleri denemeyi derhal kes ve oturumu banla.
                    tracing::warn!(
                        "[TAKEAWAY] Al Götür isteğinde HTTP 403 alındı: {} (id: {}). Oturum karantinaya alınıyor ve Al Götür döngüsü durduruluyor.",
                        fast_name,
                        fast_id
                    );
                    pool.trip_session_ban(
                        session,
                        &format!("Takeaway HTTP 403 - {} (id: {})", fast_name, fast_id),
                    )
                    .await;
                    break;
                } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    let streak = KYKYEMEK_COM_429_STREAK.fetch_add(1, Ordering::Relaxed) + 1;
                    tracing::warn!(
                        "[TAKEAWAY] Al Götür HTTP 429 hız sınırı (streak: {}). Döngü durduruluyor.",
                        streak
                    );
                    if streak >= 3 {
                        pool.trip_session_ban(
                            session,
                            &format!("Takeaway ısrarcı HTTP 429 - {}", fast_name),
                        )
                        .await;
                    }
                    break;
                } else {
                    tracing::warn!(
                        "[TAKEAWAY] Dinamik Al Götür çekilemedi (HTTP {}): {} (id: {}). Statik fallback kullanılacak.",
                        status,
                        fast_name,
                        fast_id
                    );
                }
            }
            Err(err) => {
                tracing::warn!(
                    "[TAKEAWAY] Dinamik Al Götür isteği başarısız oldu: {} (id: {}): {}. Statik fallback kullanılacak.",
                    fast_name,
                    fast_id,
                    err
                );
            }
        }

        // Sıkı sönümleme: insani bekleme süresi (6.0 - 12.0 sn).
        let delay_ms = rand::thread_rng().gen_range(6000..=12000);
        if sleep_cancelable(delay_ms, shutdown_rx).await {
            break;
        }
    }

    let parsed_menus = parse_kykyemek_html(&html_content, &city.slug, kyk_meal_type);
    let mut count = 0;

    let incoming_days: Vec<(NaiveDate, Vec<String>)> = parsed_menus
        .iter()
        .map(|m| {
            let dishes = m
                .dishes
                .iter()
                .flat_map(|group| group.iter().map(|c| c.name.clone()))
                .collect();
            (m.date, dishes)
        })
        .collect();

    let stale_match = crate::quality::stale_detector::StaleSequenceDetector::check_stale_for_city(
        db,
        city.id,
        meal_type_enum.clone(),
        &incoming_days,
    )
    .await
    .unwrap_or(None);

    let (batch_source_type, batch_status_override) = if let Some(ref stale) = stale_match {
        let alert_msg = format!(
            "Bayat veri serisi algılandı! Şehir: {}, Öğün: {:?}, Gün aralığı: {}-{} ({} ardışık gün geçen ayla birebir aynı). Gelen bülten karantinaya alınıyor.",
            city.name, meal_type_enum, stale.start_date, stale.end_date, stale.matching_days_count
        );
        tracing::warn!("{}", alert_msg);
        let _ = shared::infra::alerting::AlertingService::send_webhook_alert(&alert_msg).await;
        ("kykyemek-stale".to_string(), Some(MenuStatusEnum::Pending))
    } else {
        ("kykyemek".to_string(), None)
    };

    for menu in parsed_menus {
        // Öğün Doğrulama Kalkanı: Eğer kart açıkça başka bir öğün olduğunu beyan ediyorsa,
        // yanlış öğün türüyle kaydedilmesini kesinlikle engelle.
        if let Some(ref detected) = menu.detected_meal
            && *detected != meal_type_enum
        {
            tracing::warn!(
                "[MEAL-GUARD] {} şehri için {} ({:?}) menüsü istendi ancak kart açıkça {:?} beyan ediyor! Hatalı öğün kaydı engellendi.",
                city.name,
                kyk_meal_type,
                meal_type_enum,
                detected
            );
            continue;
        }

        upsert_menu(
            db,
            city.id,
            menu.date,
            meal_type_enum.clone(),
            batch_source_type.clone(),
            None,
            menu.dishes,
            vec![], // celiac_dishes
            menu.takeaways,
            batch_status_override.clone(),
            menu.min_calories,
            menu.max_calories,
        )
        .await?;
        count += 1;
    }

    Ok(Some(count))
}

// GÜVENLİK NOTU: "kepce-kullanici" kaynağı `upsert_menu` içinde otomatik
// APPROVED yapılır ve önceliği kykyemek'ten yüksektir. Bu kaynak türü YALNIZCA
// operatörün lokal drop-zone klasöründen (file_ingest) gelmelidir. Kullanıcı
// kaynaklı API akışları (ingestion) bu fonksiyona bağlanırsa otomatik onay
// moderation bypass'ına dönüşür - bu tabloyu değiştirirken bunu göz önünde tut.
#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ActiveModelTrait, Set};
    use shared::entities::{menu_dishes, menus};

    #[test]
    fn test_sanitize_dish_name() {
        assert_eq!(sanitize_dish_name("<b>Kuru Fasulye</b>"), "Kuru Fasulye");
        assert_eq!(
            sanitize_dish_name("<script>alert(1)</script>Pilav"),
            "alert(1)Pilav"
        );
        assert_eq!(sanitize_dish_name("Tavuk &amp; Pilav"), "Tavuk & Pilav");
        assert_eq!(sanitize_dish_name("Köfte &lt;Leziz&gt;"), "Köfte <Leziz>");
        assert_eq!(sanitize_dish_name("Köfte < 100g"), "Köfte < 100g");
        assert_eq!(
            sanitize_dish_name("  Çorba   ve   Ekmek  "),
            "Çorba ve Ekmek"
        );
        assert_eq!(sanitize_dish_name("Bal+tereyağ"), "Bal + tereyağ");
        assert_eq!(
            sanitize_dish_name("Tavuk Sote +Pilav"),
            "Tavuk Sote + Pilav"
        );
    }

    #[tokio::test]
    async fn test_menu_cryptographic_chain_integrity() {
        dotenvy::dotenv().ok();
        let Ok(database_url) = std::env::var("DATABASE_URL") else {
            return;
        };
        let Ok(db) = sea_orm::Database::connect(&database_url).await else {
            return;
        };

        // 1. Ensure test city exists or create one
        let test_city_slug = "integrity_test_city";
        let existing_city = cities::Entity::find()
            .filter(cities::Column::Slug.eq(test_city_slug))
            .one(&db)
            .await
            .unwrap();

        let city_id = match existing_city {
            Some(c) => c.id,
            None => {
                let new_city = cities::ActiveModel {
                    name: Set("Integrity Test City".to_string()),
                    slug: Set(test_city_slug.to_string()),
                    ..Default::default()
                };
                new_city.insert(&db).await.unwrap().id
            }
        };

        // Clean up any existing menus for this city to ensure clean state
        let _ = menus::Entity::delete_many()
            .filter(menus::Column::CityId.eq(city_id))
            .exec(&db)
            .await;

        // 2. Upsert Day 1 Menu (will be the genesis for this test run)
        let date1 = NaiveDate::from_ymd_opt(2026, 7, 14).unwrap();
        let dishes1 = vec![
            vec![crate::domain::models::MenuComponent {
                name: "Mercimek Çorbası".to_string(),
                amount: None,
                calories: None,
                category: None,
            }],
            vec![crate::domain::models::MenuComponent {
                name: "Tavuk Izgara".to_string(),
                amount: None,
                calories: None,
                category: None,
            }],
        ];
        upsert_menu(
            &db,
            city_id,
            date1,
            shared::entities::sea_orm_active_enums::MealTypeEnum::Dinner,
            "test_scraper".to_string(),
            None, // submitted_by
            dishes1,
            vec![],
            vec![],
            Some(shared::entities::sea_orm_active_enums::MenuStatusEnum::Approved),
            None,
            None,
        )
        .await
        .expect("Day 1 menu upsert failed");

        // Fetch Day 1 Menu and verify hash exists
        let menu1 = menus::Entity::find()
            .filter(menus::Column::CityId.eq(city_id))
            .filter(menus::Column::ServeDate.eq(date1))
            .one(&db)
            .await
            .unwrap()
            .expect("Day 1 menu should exist");

        let hash1 = menu1
            .merkle_root
            .expect("Day 1 menu should have a hash calculated");

        // 3. Upsert Day 2 Menu (references Day 1 in the hash chain)
        let date2 = NaiveDate::from_ymd_opt(2026, 7, 15).unwrap();
        let dishes2 = vec![
            vec![crate::domain::models::MenuComponent {
                name: "Ezogelin Çorbası".to_string(),
                amount: None,
                calories: None,
                category: None,
            }],
            vec![crate::domain::models::MenuComponent {
                name: "Et Döner".to_string(),
                amount: None,
                calories: None,
                category: None,
            }],
        ];
        upsert_menu(
            &db,
            city_id,
            date2,
            shared::entities::sea_orm_active_enums::MealTypeEnum::Dinner,
            "test_scraper".to_string(),
            None, // submitted_by
            dishes2,
            vec![],
            vec![],
            Some(shared::entities::sea_orm_active_enums::MenuStatusEnum::Approved),
            None,
            None,
        )
        .await
        .expect("Day 2 menu upsert failed");

        // Fetch Day 2 Menu
        let menu2 = menus::Entity::find()
            .filter(menus::Column::CityId.eq(city_id))
            .filter(menus::Column::ServeDate.eq(date2))
            .one(&db)
            .await
            .unwrap()
            .expect("Day 2 menu should exist");

        // Verify hash link references Day 1's hash correctly!
        let hash2 = menu2
            .merkle_root
            .expect("Day 2 menu should have a hash calculated");
        assert_eq!(menu2.previous_hash, Some(hash1.clone()));
        assert_ne!(hash1, hash2);

        // Clean up test menus and city
        let _ = menus::Entity::delete_many()
            .filter(menus::Column::CityId.eq(city_id))
            .exec(&db)
            .await;

        let _ = cities::Entity::delete_by_id(city_id).exec(&db).await;
    }

    #[tokio::test]
    #[ignore = "Live external network test"]
    async fn test_live_kyk_token() {
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .build()
            .unwrap();
        let token = super::fetch_antiforgery_token(&client).await;
        println!("Extracted token: {:?}", token);
        assert!(token.is_ok());
    }

    #[tokio::test]
    #[ignore = "Live external network test"]
    async fn test_live_get_menu() {
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .build()
            .unwrap();
        let token = super::fetch_antiforgery_token(&client).await.unwrap();
        let res = client
            .get("https://kykyemek.com/Menu/GetDailyMenu/istanbul")
            .query(&[
                ("city", "istanbul"),
                ("mealType", "true"),
                ("monthShift", "0"),
                ("hidePast", "false"),
            ])
            .header("User-Agent", super::BROWSER_UA)
            .header("sec-ch-ua", super::SEC_CH_UA)
            .header("sec-ch-ua-mobile", "?0")
            .header("sec-ch-ua-platform", "\"Windows\"")
            .header("X-Requested-With", "XMLHttpRequest")
            .header("RequestVerificationToken", token.as_str())
            .header("Referer", "https://kykyemek.com/")
            .send()
            .await
            .unwrap();
        println!("Status: {}", res.status());
        let body = res.text().await.unwrap();
        println!("Body length: {}", body.len());
        assert!(body.contains("Kremal"));
    }

    #[test]
    fn test_quarantined_source_priority_and_identification() {
        use shared::infra::source_registry::SourceRegistry;
        assert!(SourceRegistry::is_quarantined("yurtmenu"));
        assert!(SourceRegistry::is_quarantined("yurtmenu.net"));
        assert!(SourceRegistry::is_quarantined("yurtmenu.com"));
        assert!(SourceRegistry::is_quarantined("yurtmenu_live"));
        assert!(SourceRegistry::is_quarantined("kykyemek-stale"));
        assert!(SourceRegistry::is_quarantined("source-quarantine"));
        assert!(!SourceRegistry::is_quarantined("kykyemek.com"));
        assert!(!SourceRegistry::is_quarantined("kykmenum.com"));
        assert!(!SourceRegistry::is_quarantined("kepce-admin"));

        // Temiz toplayıcılar (kykyemek, kykmenum), karantinalı yurtmenu (2) üzerinde yer alır
        let kykyemek_prio = SourceRegistry::resolve("kykyemek.com").priority;
        let kykmenum_prio = SourceRegistry::resolve("kykmenum.com").priority;
        let yurtmenu_prio = SourceRegistry::resolve("yurtmenu.net").priority;
        assert!(kykyemek_prio >= kykmenum_prio);
        assert!(kykmenum_prio > yurtmenu_prio);
    }

    #[test]
    fn test_check_dish_consensus() {
        use shared::entities::{dish_aliases, menu_dishes};

        let make_alias = |id: i32, name: &str| dish_aliases::Model {
            id,
            name: name.to_string(),
            dish_id: Some(id),
            created_at: None,
        };

        let make_menu_dish = |dish_alias_id: i32| menu_dishes::Model {
            id: 1,
            menu_id: 1,
            dish_alias_id,
            order_index: 0,
            package_name: "NORMAL".to_string(),
            amount: None,
            calories: None,
            is_alternative: false,
            price: None,
        };

        let existing = vec![
            (make_menu_dish(1), Some(make_alias(1, "Mercimek Çorbası"))),
            (make_menu_dish(2), Some(make_alias(2, "Orman Kebabı"))),
            (make_menu_dish(3), Some(make_alias(3, "Pirinç Pilavı"))),
            (make_menu_dish(4), Some(make_alias(4, "Ayran"))),
        ];

        // 1. En az 2 yemek eşleşiyorsa konsensüs vardır
        let incoming_match = vec![
            vec![crate::domain::models::MenuComponent::from(
                "Mercimek Çorbası",
            )],
            vec![crate::domain::models::MenuComponent::from("Orman Kebabı")],
            vec![crate::domain::models::MenuComponent::from("Bulgur Pilavı")],
        ];
        assert!(super::check_dish_consensus(&existing, &incoming_match));

        // 2. Tamamen alakasız menüde konsensüs yoktur
        let incoming_conflict = vec![
            vec![crate::domain::models::MenuComponent::from(
                "Tarhana Çorbası",
            )],
            vec![crate::domain::models::MenuComponent::from("Tavuk Sote")],
            vec![crate::domain::models::MenuComponent::from("Makarna")],
        ];
        assert!(!super::check_dish_consensus(&existing, &incoming_conflict));
    }

    #[test]
    fn test_decision_matrix_hierarchy_and_regression() {
        use shared::infra::source_registry::{SourceRegistry, TrustTier};

        let admin_meta = SourceRegistry::resolve("kepce-admin");
        let user_meta = SourceRegistry::resolve("kepce-kullanici");
        let kykyemek_meta = SourceRegistry::resolve("kykyemek");
        let kykmenum_meta = SourceRegistry::resolve("kykmenum");
        let yurtmenu_meta = SourceRegistry::resolve("yurtmenu");

        // Saha ve yönetici her zaman toplayıcıların üstündedir
        assert_eq!(admin_meta.tier, TrustTier::GroundTruth);
        assert_eq!(user_meta.tier, TrustTier::GroundTruth);
        assert!(user_meta.priority > kykyemek_meta.priority);
        assert!(kykyemek_meta.priority >= kykmenum_meta.priority);
        assert!(kykmenum_meta.priority > yurtmenu_meta.priority);

        // Karantina kaynağı güvenilir kaynağın altında kalmalıdır
        assert_eq!(yurtmenu_meta.tier, TrustTier::Quarantined);
        assert_ne!(kykyemek_meta.tier, TrustTier::Quarantined);
    }

    #[tokio::test]
    async fn test_upsert_menu_deduplicates_dish_across_slots() {
        dotenvy::dotenv().ok();
        let Ok(database_url) = std::env::var("DATABASE_URL") else {
            return;
        };
        let Ok(db) = sea_orm::Database::connect(&database_url).await else {
            return;
        };

        // Test şehri hazırla
        let test_city_slug = "dedup_test_city";
        let city_id = match cities::Entity::find()
            .filter(cities::Column::Slug.eq(test_city_slug))
            .one(&db)
            .await
            .unwrap()
        {
            Some(c) => c.id,
            None => {
                cities::ActiveModel {
                    name: Set("Dedup Test City".to_string()),
                    slug: Set(test_city_slug.to_string()),
                    ..Default::default()
                }
                .insert(&db)
                .await
                .unwrap()
                .id
            }
        };

        let date = NaiveDate::from_ymd_opt(2099, 1, 1).unwrap();
        let _ = menus::Entity::delete_many()
            .filter(menus::Column::CityId.eq(city_id))
            .filter(menus::Column::ServeDate.eq(date))
            .exec(&db)
            .await;

        // Aynı yemek iki farklı slotta: unique constraint
        // (menu_id, dish_alias_id, package_name) ihlal edilmemeli.
        let dishes = vec![
            vec![crate::domain::models::MenuComponent::from(
                "Mercimek Çorbası",
            )],
            vec![crate::domain::models::MenuComponent::from(
                "Mercimek Çorbası",
            )],
            vec![crate::domain::models::MenuComponent::from("Pirinç Pilavı")],
        ];

        let res = super::upsert_menu(
            &db,
            city_id,
            date,
            MealTypeEnum::Dinner,
            "kepce-admin".to_string(),
            None,
            dishes,
            vec![],
            vec![],
            None,
            None,
            None,
        )
        .await;

        assert!(res.is_ok(), "upsert_menu hata verdi: {:?}", res.err());

        // Aynı yemek yalnızca bir kez kaydedilmiş olmalı
        let menu = menus::Entity::find()
            .filter(menus::Column::CityId.eq(city_id))
            .filter(menus::Column::ServeDate.eq(date))
            .one(&db)
            .await
            .unwrap()
            .expect("menü oluşturulmalıydı");
        let count = menu_dishes::Entity::find()
            .filter(menu_dishes::Column::MenuId.eq(menu.id))
            .all(&db)
            .await
            .unwrap()
            .len();
        assert_eq!(count, 2, "aynı yemek iki slotta tekrar etmemeli");

        // Temizlik
        let _ = menus::Entity::delete_many()
            .filter(menus::Column::CityId.eq(city_id))
            .exec(&db)
            .await;
    }

    #[test]
    fn test_mask_proxy_url() {
        assert_eq!(
            super::mask_proxy_url("http://user:secret123@1.2.3.4:8080"),
            "http://***@1.2.3.4:8080"
        );
        assert_eq!(
            super::mask_proxy_url("http://1.2.3.4:8080"),
            "http://1.2.3.4:8080"
        );
        assert_eq!(
            super::mask_proxy_url("socks5://admin:pass@proxy.example.com:1080"),
            "socks5://***@proxy.example.com:1080"
        );
    }

    #[test]
    fn test_normalize_proxy_url() {
        // Standard provider format (IP:PORT:USER:PASS)
        assert_eq!(
            super::normalize_proxy_url("http://198.51.100.1:6641:testuser:testpass").unwrap(),
            "http://testuser:testpass@198.51.100.1:6641"
        );
        // With leading and trailing quotes from environment / secrets
        assert_eq!(
            super::normalize_proxy_url("\"http://198.51.100.2:6014:testuser:testpass").unwrap(),
            "http://testuser:testpass@198.51.100.2:6014"
        );
        assert_eq!(
            super::normalize_proxy_url("http://198.51.100.3:5628:testuser:testpass\"").unwrap(),
            "http://testuser:testpass@198.51.100.3:5628"
        );
        // Reverse format (USER:PASS:IP:PORT)
        assert_eq!(
            super::normalize_proxy_url("testuser:testpass:198.51.100.1:6641").unwrap(),
            "http://testuser:testpass@198.51.100.1:6641"
        );
        // Simple IP:PORT without credentials
        assert_eq!(
            super::normalize_proxy_url("198.51.100.1:6641").unwrap(),
            "http://198.51.100.1:6641"
        );
        // Empty or whitespace
        assert!(super::normalize_proxy_url("   ").is_none());
        assert!(super::normalize_proxy_url("\"\"").is_none());
    }

    #[test]
    fn test_extract_token_from_html_variants() {
        // 1. Script tag dynamic JavaScript token
        let script_html = r#"
        <script>
            function gettoken() {
                var token = '<input name="__RequestVerificationToken" type="hidden" value="CfDJ8MnQc0UX6iROqbbU3nDv6TM7u" />';
                token = $(token).val();
                return token;
            }
        </script>
        "#;
        assert_eq!(
            super::extract_token_from_html(script_html).unwrap(),
            "CfDJ8MnQc0UX6iROqbbU3nDv6TM7u"
        );

        // 2. Standard form input
        let form_html = r#"<form><input name="__RequestVerificationToken" type="hidden" value="token_val_123" /></form>"#;
        assert_eq!(
            super::extract_token_from_html(form_html).unwrap(),
            "token_val_123"
        );

        // 3. Reversed value/name order
        let rev_html =
            r#"<input value="token_val_rev" type="hidden" name="__RequestVerificationToken" />"#;
        assert_eq!(
            super::extract_token_from_html(rev_html).unwrap(),
            "token_val_rev"
        );

        // 4. JS object/variable fallback
        let js_html = r#"var config = { "__RequestVerificationToken": "token_val_json" };"#;
        assert_eq!(
            super::extract_token_from_html(js_html).unwrap(),
            "token_val_json"
        );

        // 5. Meta tag fallback
        let meta_html = r#"<meta name="request-verification-token" content="token_val_meta">"#;
        assert_eq!(
            super::extract_token_from_html(meta_html).unwrap(),
            "token_val_meta"
        );
    }

    #[test]
    fn test_slug_to_kykyemek_city_param() {
        assert_eq!(super::slug_to_kykyemek_city_param("ankara"), "Ankara");
        assert_eq!(super::slug_to_kykyemek_city_param("eskisehir"), "Eskişehir");
        assert_eq!(
            super::slug_to_kykyemek_city_param("kahramanmaras"),
            "Kahramanmaraş"
        );
        assert_eq!(super::slug_to_kykyemek_city_param("maras"), "Kahramanmaraş");
        assert_eq!(super::slug_to_kykyemek_city_param("konya"), "Konya");
        assert_eq!(super::slug_to_kykyemek_city_param("sakarya"), "Sakarya");
        assert_eq!(
            super::slug_to_kykyemek_city_param("custom_city"),
            "custom_city"
        );
    }

    #[test]
    fn test_kykyemek_pool_direct_mode() {
        let default_client = reqwest::Client::new();
        let pool = super::KykYemekClientPool::new(None, default_client);
        assert!(matches!(pool, super::KykYemekClientPool::Direct(_)));

        let session = pool.acquire_session();
        assert!(session.is_some());
        let s = session.unwrap();
        assert_eq!(s.endpoint_label, "direct");
        assert!(s.proxy_idx.is_none());
    }

    #[test]
    fn test_kykyemek_pool_proxy_parsing_and_rotation() {
        let default_client = reqwest::Client::new();
        let pool = super::KykYemekClientPool::new(
            Some("http://user:pass1@127.0.0.1:8081, http://127.0.0.1:8082"),
            default_client,
        );

        if let super::KykYemekClientPool::Proxied { entries, .. } = &pool {
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].endpoint_label, "http://***@127.0.0.1:8081");
            assert_eq!(entries[1].endpoint_label, "http://127.0.0.1:8082");

            let s1 = pool.acquire_session().unwrap();
            let s2 = pool.acquire_session().unwrap();
            assert_ne!(s1.endpoint_label, s2.endpoint_label);

            // Proxy 0'ı banla
            entries[0]
                .banned_until
                .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
            let s3 = pool.acquire_session().unwrap();
            assert_eq!(s3.endpoint_label, "http://127.0.0.1:8082");

            // İkisini de banla
            entries[1]
                .banned_until
                .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
            assert!(pool.acquire_session().is_none());

            // Sıfırla
            pool.reset_bans();
            assert!(pool.acquire_session().is_some());
        } else {
            panic!("Havuz Proxied modda oluşturulmalıydı");
        }
    }

    #[test]
    fn test_kykyemek_pool_shuffle_bag_distribution() {
        let raw = (0..10)
            .map(|i| format!("http://127.0.0.1:800{}", i))
            .collect::<Vec<_>>()
            .join(",");
        let pool = super::KykYemekClientPool::new(Some(&raw), reqwest::Client::new());
        let mut seen = std::collections::HashSet::new();
        for _ in 0..10 {
            let session = pool.acquire_session().unwrap();
            seen.insert(session.endpoint_label);
        }
        assert_eq!(
            seen.len(),
            10,
            "Shuffle bag her 10 çekişlik döngüde 10 proxy'nin her birini tam olarak 1 kez seçmelidir"
        );
    }
}
