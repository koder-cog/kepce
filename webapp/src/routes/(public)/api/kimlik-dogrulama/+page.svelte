<script>
  import ContentPage from '$lib/components/layout/ContentPage.svelte';
  import Seo from '$lib/components/ui/Seo.svelte';

  const schema = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'BreadcrumbList',
        itemListElement: [
          {
            '@type': 'ListItem',
            position: 1,
            name: 'Ana Sayfa',
            item: 'https://kepce.org/'
          },
          {
            '@type': 'ListItem',
            position: 2,
            name: 'API',
            item: 'https://kepce.org/api'
          },
          {
            '@type': 'ListItem',
            position: 3,
            name: 'Kimlik Doğrulama',
            item: 'https://kepce.org/api/kimlik-dogrulama'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/kimlik-dogrulama#webpage',
        url: 'https://kepce.org/api/kimlik-dogrulama',
        name: 'Kimlik Doğrulama | Kepçe API',
        description:
          'E-postasız hesap mimarisi, Crockford Base32 kurtarma anahtarları, JWT oturum yönetimi ve geliştirici API anahtarı uç noktaları.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Kimlik Doğrulama | Kepçe API"
  description="E-postasız hesap mimarisi, Crockford Base32 kurtarma anahtarları, JWT oturum yönetimi ve geliştirici API anahtarı uç noktaları."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/kimlik-dogrulama"
  {schema}
/>

<ContentPage title="Kimlik Doğrulama" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kepçe, e-posta adresi veya telefon numarası talep etmez. Hesap doğrulama ve parola sıfırlama
    işlemleri Crockford Base32 kurtarma anahtarlarıyla yürütülür.
  </p>

  <h2>Kurtarma Anahtarı</h2>
  <p>
    Kayıt sırasında her kullanıcı için karışıklığa yol açan O, I, L, U karakterlerinin çıkarıldığı
    Crockford Base32 alfabesiyle 5 bloklu bir kurtarma anahtarı üretilir:
  </p>
  <pre data-lang="text"><code>kpc-7x9mw-4q2k8-nb3vz-pr6ty-9ck2d</code></pre>
  <ul>
    <li>Anahtar sunucuda açık metin olarak saklanmaz, BLAKE3 özetiyle tutulur.</li>
    <li>
      Yeni açılan hesaplar başlangıçta doğrulanmamış (<code>is_verified: false</code>) durumdadır.
      Kullanıcının anahtarı kaydettiğini teyit etmek için son 5 karakterlik bloğu (örneğin
      <code>9ck2d</code>) <code>POST /api/v1/auth/confirm-recovery</code> uç noktasına göndermesi gerekir.
    </li>
    <li>
      Kurtarma anahtarıyla şifre sıfırlandığında eski anahtar geçersiz kalır, yeni bir anahtar
      üretilir ve aktif tüm oturumlar sonlandırılır.
    </li>
  </ul>

  <h2>Rumuz Kuralları</h2>
  <p>
    Kullanıcı adları 3 ile 32 karakter arasında olmalı, harfle başlamalı ve yalnızca alfanümerik
    karakterler ile tekil alt çizgi (_) veya tire (-) içermelidir. Doğrulama kuralı şöyledir:
  </p>
  <pre data-lang="regex"><code>^[a-zA-Z][a-zA-Z0-9]*(?:[_-][a-zA-Z0-9]+)*$</code></pre>
  <p>
    admin, kepce, moderator, anonim, silinmis, destek, system ve bot rumuzları rezerve edilmiştir.
    Ayrıca telefon numarası biçimindeki rumuzlar kabul edilmez.
  </p>

  <h2>Oturum Uç Noktaları</h2>
  <p>
    Başarılı giriş ve kayıt işlemlerinde sunucu hem JSON gövdesinde 15 dakika geçerli JWT erişim
    jetonunu döner hem de tarayıcılar için <code>HttpOnly</code> ve <code>SameSite=Strict</code>
    özellikli çerezleri ayarlar. Erişim çerezi 15 dakika, yenileme çerezi 30 gün,
    <code>remember: true</code> seçildiğinde ise 90 gün geçerlidir.
  </p>

  <h3>1. Kayıt Ol</h3>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/auth/register</code></pre>
  <pre data-lang="json"><code
      >&#123;
  "nickname": "tuzlu_mercimek_42",
  "password": "GucluParola123!",
  "default_city_slug": "istanbul"
&#125;</code
    ></pre>
  <p>
    Yanıt olarak <code>user</code> profil nesnesi ile <code>token</code> ve yalnızca bu yanıtta bir
    kez gösterilen açık <code>recovery_key</code> döner.
  </p>

  <h3>2. Kurtarma Anahtarı Son Blok Teyidi</h3>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/auth/confirm-recovery</code></pre>
  <pre data-lang="json"><code
      >&#123;
  "last_block": "9ck2d"
&#125;</code
    ></pre>
  <p>
    Teyit başarılı olduğunda hesabın <code>is_verified</code> alanı <code>true</code> olur ve yorum, oy
    ile API anahtarı yetkileri açılır.
  </p>

  <h3>3. Giriş Yap</h3>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/auth/login</code></pre>
  <pre data-lang="json"><code
      >&#123;
  "identifier": "tuzlu_mercimek_42",
  "password": "GucluParola123!",
  "remember": true
&#125;</code
    ></pre>
  <p>
    <code>identifier</code> alanına <code>@</code> içeren bir e-posta adresi girilirse sunucu
    <code>400 Bad Request</code> ile e-posta tutulmadığını belirten açıklayıcı bir uyarı döner.
  </p>

  <h3>4. Kurtarma Anahtarı Yenileme</h3>
  <ul>
    <li>
      <code>POST /api/v1/auth/regenerate-recovery</code>: Oturumu açık olan kullanıcının mevcut
      şifresini doğrulayarak yeni bir kurtarma anahtarı üretmesini sağlar. Hesap tekrar
      <code>is_verified = false</code> durumuna geçer.
    </li>
    <li>
      <code>POST /api/v1/auth/password-reset</code>: Şifresini unutan kullanıcının
      <code>nickname</code> ile <code>recovery_key</code> ve <code>new_password</code>
      alanlarını göndererek şifresini sıfırlamasını sağlar. Yanıtta yeni üretilen
      <code>recovery_key</code> döner.
    </li>
  </ul>

  <h3>5. Jeton Yenileme</h3>
  <ul>
    <li>
      <code>POST /api/v1/auth/refresh</code>: Çerezdeki <code>kepce_refresh_token</code> jetonunu doğrular,
      veritabanındaki eski oturum kaydını siler ve yeni bir erişim ile yenileme jetonu çifti üretir.
    </li>
    <li>
      <code>POST /api/v1/auth/logout</code>: Yalnızca mevcut cihazdaki oturumu veritabanından siler
      ve çerezleri sıfırlar. Kullanıcının diğer cihazlardaki oturumları açık kalır.
    </li>
  </ul>

  <h2>Hesap Yönetimi</h2>
  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Metot ve Yol</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>GET /api/v1/auth/me</code></td>
          <td>Oturumu açık kullanıcının tam profilini, rozetlerini ve bildirim ayarlarını döner.</td
          >
        </tr>
        <tr>
          <td><code>PUT /api/v1/auth/me</code></td>
          <td
            >Profil ve bildirim saatlerini günceller. Rumuz veya şifre değiştiriliyorsa <code
              >current_password</code
            > zorunludur.</td
          >
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/me</code></td>
          <td>Mevcut şifreyi doğrulayarak hesabı kalıcı olarak siler.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/avatar</code></td>
          <td
            >En fazla 5MB boyutunda avatar dosyası alır, EXIF verilerini temizler ve 256x256 WebP
            olarak kaydeder.</td
          >
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/avatar</code></td>
          <td>Kullanıcının profil fotoğrafını siler.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/auth/me/sessions</code></td>
          <td
            >Aktif oturum listesi döner: <code>id</code>, <code>subnet_hash</code> ile
            <code>last_used_at</code>
            ve <code>is_current</code>.</td
          >
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/me/sessions/&#123;id&#125;</code></td>
          <td>Belirtilen oturumu uzaktan sonlandırır.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/auth/me/favorites</code></td>
          <td>Favori yemek ID listesini döner.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/me/favorites/toggle</code></td>
          <td><code>&#123;"dish_id": 12&#125;</code> ile yemeği favorilere ekler veya çıkarır.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/me/pinned/toggle</code></td>
          <td
            ><code>&#123;"dish_id": 12&#125;</code> ile yemeği profil vitrinine sabitler veya kaldırır.</td
          >
        </tr>
        <tr>
          <td><code>GET /api/v1/auth/me/notifications</code></td>
          <td>Kullanıcı bildirimlerini yeniden eskiye doğru listeler.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/me/notifications/mark-read</code></td>
          <td><code>&#123;"id": 45&#125;</code> ile tek bir bildirimi okundu işaretler.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/me/notifications/mark-all-read</code></td>
          <td>Tüm bildirimleri okundu işaretler.</td>
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/me/notifications</code></td>
          <td>Tüm bildirimleri siler.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Geliştirici Portalı</h2>
  <p>
    Doğrulanmış kullanıcılar kendi projelerini ve API anahtarlarını programatik olarak da
    yönetebilir:
  </p>
  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Metot ve Yol</th>
          <th>Gövde / Parametre</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>GET /api/v1/auth/projects</code></td>
          <td>-</td>
          <td>Kullanıcının projelerini listeler.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/projects</code></td>
          <td><code>&#123;"name": "KampusBot"&#125;</code></td>
          <td>Yeni proje oluşturur. Proje adı 4 ile 30 karakter arasında olmalıdır.</td>
        </tr>
        <tr>
          <td><code>PUT /api/v1/auth/projects/&#123;id&#125;</code></td>
          <td><code>&#123;"name": "YeniAd"&#125;</code></td>
          <td>Proje adını günceller.</td>
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/projects/&#123;id&#125;</code></td>
          <td>-</td>
          <td>Projeyi siler.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/auth/projects/usage</code></td>
          <td><code>?project_id=all&amp;days=28</code></td>
          <td>Günlük istek ve hata sayılarını döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/auth/apikeys</code></td>
          <td>-</td>
          <td
            >Mevcut API anahtarlarını listeler. Güvenlik için yalnızca 10 karakterlik önek döner.</td
          >
        </tr>
        <tr>
          <td><code>POST /api/v1/auth/apikeys</code></td>
          <td><code>&#123;"project_id": "...", "name": "Prod"&#125;</code></td>
          <td
            >Yeni <code>kp_live_...</code> anahtarı üretir. Tam anahtar yalnızca bu yanıtta döner.</td
          >
        </tr>
        <tr>
          <td><code>DELETE /api/v1/auth/apikeys/&#123;id&#125;</code></td>
          <td>-</td>
          <td>API anahtarını iptal eder ve siler.</td>
        </tr>
      </tbody>
    </table>
  </div>
</ContentPage>
