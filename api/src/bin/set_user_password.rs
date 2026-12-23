use anyhow::{Context, Result, bail};
use bcrypt::{DEFAULT_COST, hash};
use chrono::Utc;
use clap::{Parser, Subcommand};
use rand::Rng;
use sea_orm::{ActiveModelTrait, ColumnTrait, Database, EntityTrait, QueryFilter, Set};
use shared::entities::users;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Kepçe Kullanıcı Kimlik ve Şifre Yönetim Aracı
#[derive(Parser)]
#[command(
    name = "set_user_password",
    about = "Kepçe Kullanıcı Kimlik, Şifre ve Kurtarma Anahtarı Yönetim Aracı",
    version = "0.6.0"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Kurtarma kodu bulunmayan (eski SSO) veya filtrelenen kullanıcıları listeler
    List {
        /// İsteğe bağlı kullanıcı adı arama filtresi (büyük/küçük harf duyarsız)
        #[arg(short, long)]
        query: Option<String>,
    },
    /// Kullanıcıya yeni şifre ve kurtarma kodu atar
    Set {
        /// Hedef kullanıcı adı (nickname)
        nickname: String,

        /// Şifreyi terminalden etkileşimli ve maskeli olarak girmek için
        #[arg(long, conflicts_with = "stdin")]
        prompt: bool,

        /// Şifreyi standart girdiden (stdin / pipe) okumak için
        #[arg(long, conflicts_with = "prompt")]
        stdin: bool,

        /// Üretilen şifre veya kurtarma anahtarının 0600 izniyle yazılacağı yeni dosya yolu
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

/// Üretilen gizli bilgileri standart çıktıya yazmadan yalnızca sahibi tarafından okunabilen (0600) yeni dosyaya kaydeder
fn write_secret_file(
    path: &Path,
    nickname: &str,
    generated_password: Option<&str>,
    generated_recovery_key: Option<&str>,
) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options.open(path).with_context(|| {
        format!(
            "Çıktı dosyası oluşturulamadı (mevcut dosyanın üzerine yazılmaz): {}",
            path.display()
        )
    })?;

    writeln!(file, "Kullanıcı Adı    : {}", nickname)?;
    if let Some(pw) = generated_password {
        writeln!(file, "Üretilen Şifre   : {}", pw)?;
    }
    if let Some(rk) = generated_recovery_key {
        writeln!(file, "Kurtarma Anahtarı: {}", rk)?;
    }
    file.flush()?;
    Ok(())
}

/// Tahmin edilebilir önek içermeyen, CSPRNG tabanlı, 24 karakterlik yüksek entropili parola üretir (~144 bit)
fn generate_high_entropy_password() -> String {
    const CHARSET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%^&*-_+=?";
    let mut rng = rand::thread_rng();
    (0..24)
        .map(|_| {
            let idx = rng.gen_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let db_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgresql://kepce_admin:SIFRE@127.0.0.1:5432/kepce".to_string());

    let cli = Cli::parse();
    let db = Database::connect(&db_url).await.context(
        "Veritabanı bağlantısı kurulamadı. Lütfen DATABASE_URL ortam değişkenini kontrol edin.",
    )?;

    match cli.command {
        Commands::List { query } => {
            let mut select = users::Entity::find();

            if let Some(term) = query {
                let pattern = format!("%{}%", term.to_lowercase());
                select = select.filter(
                    sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                        sea_orm::sea_query::Expr::col(users::Column::Nickname),
                    ))
                    .like(&pattern),
                );
            } else {
                // Filtre verilmemişse kurtarma kodu bulunmayan (eski Google SSO vb.) hesapları getir
                select = select.filter(users::Column::RecoveryKeyHash.is_null());
            }

            let user_list = select.all(&db).await?;

            if user_list.is_empty() {
                println!("Kriterlere uyan kullanıcı bulunamadı.");
                return Ok(());
            }

            println!("\nBulunan Kullanıcılar ({} adet):", user_list.len());
            println!(
                "{:<38} | {:<25} | {:<10} | {:<12} | Kurtarma Kodu",
                "ID", "Kullanıcı Adı", "Rol", "Onaylı"
            );
            println!("{}", "-".repeat(95));

            for u in user_list {
                let has_recovery = if u.recovery_key_hash.is_some() {
                    "Mevcut"
                } else {
                    "YOK (Eski SSO)"
                };
                println!(
                    "{:<38} | {:<25} | {:<10?} | {:<12} | {}",
                    u.id, u.nickname, u.role, u.is_verified, has_recovery
                );
            }
            println!();
        }
        Commands::Set {
            nickname,
            prompt,
            stdin,
            output,
        } => {
            let lower_target = nickname.to_lowercase();

            let user_opt = users::Entity::find()
                .filter(
                    sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                        sea_orm::sea_query::Expr::col(users::Column::Nickname),
                    ))
                    .eq(&lower_target),
                )
                .one(&db)
                .await?;

            let user = match user_opt {
                Some(u) => u,
                None => {
                    bail!(
                        "'{}' kullanıcı adına sahip hesap veritabanında bulunamadı.",
                        nickname
                    );
                }
            };

            let will_generate_password = !prompt && !stdin;
            let will_generate_recovery_key = user.recovery_key_hash.is_none();
            if (will_generate_password || will_generate_recovery_key) && output.is_none() {
                bail!(
                    "Üretilen şifre veya kurtarma anahtarı güvenlik gereği standart çıktıya yazdırılmaz. --output <DOSYA> ile yeni bir çıktı dosyası belirtin."
                );
            }
            if let Some(ref path) = output
                && path.exists()
            {
                bail!(
                    "Çıktı dosyası zaten mevcut, üzerine yazılmaz: {}",
                    path.display()
                );
            }

            // Şifre alımı: ps aux veya shell geçmişine sızmayı önleyen güvenli akış
            let (raw_password, is_generated) = if prompt {
                let pass = rpassword::prompt_password("Yeni şifreyi giriniz (ekranda gizlenir): ")
                    .context("Şifre okunurken hata oluştu")?;
                if pass.trim().len() < 8 {
                    bail!("Şifre en az 8 karakter olmalıdır.");
                }
                (pass, false)
            } else if stdin {
                let mut buffer = String::new();
                io::stdin()
                    .read_to_string(&mut buffer)
                    .context("Standart girdiden (stdin) şifre okunamadı")?;
                let trimmed = buffer.trim_end_matches(&['\r', '\n'][..]).to_string();
                if trimmed.len() < 8 {
                    bail!("Stdin üzerinden gelen şifre en az 8 karakter olmalıdır.");
                }
                (trimmed, false)
            } else {
                // Varsayılan: CSPRNG ile 24 karakterlik yüksek entropili güvenli geçici şifre
                (generate_high_entropy_password(), true)
            };

            let password_hash =
                hash(&raw_password, DEFAULT_COST).context("Bcrypt şifre özeti oluşturulamadı")?;

            let mut active: users::ActiveModel = user.clone().into();
            active.password_hash = Set(password_hash);
            active.updated_at = Set(Some(Utc::now().into()));

            let mut generated_recovery_key = None;

            // Eğer kullanıcının Crockford kurtarma anahtarı yoksa (Google SSO geçişi) otomatik üret
            if will_generate_recovery_key {
                let recovery_key = api::core::crypto::generate_secure_recovery_key();
                let full_hash = api::core::crypto::hash_recovery_key(&recovery_key);
                active.recovery_key_hash = Set(Some(full_hash));
                active.is_verified = Set(true);
                generated_recovery_key = Some(recovery_key);
            }

            let wrote_secret_path = if is_generated || generated_recovery_key.is_some() {
                let output_path = output
                    .as_deref()
                    .context("Üretilen gizli bilgiler için çıktı dosyası gerekli")?;
                write_secret_file(
                    output_path,
                    &user.nickname,
                    is_generated.then_some(raw_password.as_str()),
                    generated_recovery_key.as_deref(),
                )?;
                Some(output_path)
            } else {
                None
            };

            if let Err(err) = active.update(&db).await {
                if let Some(path) = wrote_secret_path {
                    let _ = std::fs::remove_file(path);
                }
                return Err(err.into());
            }

            println!("\n✔ Kullanıcı Hesabı Başarıyla Güncellendi");
            println!("========================================================");
            println!("Kullanıcı ID    : {}", user.id);
            println!("Kullanıcı Adı   : {}", user.nickname);
            if is_generated {
                println!("Şifre Durumu    : Otomatik üretildi (çıktı dosyasına yazıldı)");
            } else {
                println!("Şifre Durumu    : Güvenli şekilde atandı (maskelendi)");
            }
            if let Some(ref path) = output
                && (is_generated || generated_recovery_key.is_some())
            {
                println!(
                    "Gizli Çıktı     : {} (0600, işiniz bitince silin)",
                    path.display()
                );
            }
            println!("========================================================\n");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_secret_file;
    use std::fs;

    #[test]
    fn write_secret_file_creates_0600_and_refuses_overwrite() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("kepce_test_secret_{}.txt", uuid::Uuid::new_v4()));

        write_secret_file(&path, "deneme", Some("pass-1234"), Some("ABCD-EFGH"))
            .expect("secret file should be created");

        let content = fs::read_to_string(&path).expect("secret file should be readable");
        assert!(content.contains("deneme"));
        assert!(content.contains("pass-1234"));
        assert!(content.contains("ABCD-EFGH"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        assert!(
            write_secret_file(&path, "deneme", Some("other"), None).is_err(),
            "existing file must not be overwritten"
        );

        let _ = fs::remove_file(&path);
    }
}
