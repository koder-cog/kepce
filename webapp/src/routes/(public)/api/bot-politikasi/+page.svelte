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
            name: 'Kazma Kuralları',
            item: 'https://kepce.org/api/bot-politikasi'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/bot-politikasi#webpage',
        url: 'https://kepce.org/api/bot-politikasi',
        name: 'Kazma Kuralları | Kepçe API',
        description:
          'Kepçe açık API servisini kullanan botlar için User-Agent kuralları, Token Bucket hız sınırları, X-API-Key kotaları ve önbellekleme ilkeleri.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Kazma Kuralları | Kepçe API"
  description="Kepçe açık API servisini kullanan botlar için User-Agent kuralları, Token Bucket hız sınırları, X-API-Key kotaları ve önbellekleme ilkeleri."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/bot-politikasi"
  {schema}
/>

<ContentPage title="Kazma Kuralları" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kepçe API servisini kullanan otomatik istemciler, Discord/Telegram botları, mobil uygulamalar ve
    veri toplama araçları sunucu kararlılığını korumak için aşağıdaki kurallara uymak zorundadır.
  </p>

  <h2>User-Agent Zorunluluğu</h2>
  <p>
    Tüm otomatik isteklerde uygulamanın adını, sürümünü ve geliştiricinin ulaşılabilir iletişim
    adresini içeren açıklayıcı bir <code>User-Agent</code> başlığı gönderilmelidir:
  </p>
  <pre data-lang="http"><code>User-Agent: KampusBot/1.0 - iletisim@ornek.com</code></pre>
  <p>
    HTTP istemci kütüphanelerinin varsayılan olarak gönderdiği <code>python-requests</code>,
    <code>axios</code>, <code>Go-http-client</code> ya da <code>curl</code> gibi jenerik başlıklar güvenlik
    duvarı tarafından şüpheli trafik sayılarak hız sınırına tabi tutulabilir veya engellenebilir.
  </p>

  <h2>Hız Sınırları</h2>
  <p>
    API uç noktaları Token Bucket algoritmasıyla hız sınırına tabi tutulur. Kategori bazlı istek
    limitleri ve süre pencereleri aşağıda listelenmiştir:
  </p>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Kategori</th>
          <th>Kapsanan Uç Noktalar</th>
          <th>Kapasite</th>
          <th>Pencere Süresi</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td>Ani Yük Koruması (SpikeArrest)</td>
          <td>Tüm <code>/api/v1/*</code> uç noktaları, IP tabanlı koruma</td>
          <td>10 istek</td>
          <td>1 saniye</td>
        </tr>
        <tr>
          <td>Genel Okuma</td>
          <td>Menü, şehir, fiyatlandırma, profil ve istatistik okuma uç noktaları</td>
          <td>240 istek</td>
          <td>60 saniye</td>
        </tr>
        <tr>
          <td>Menü Oylama</td>
          <td><code>POST /api/v1/menus/&#123;id&#125;/vote</code></td>
          <td>10 istek</td>
          <td>60 saniye</td>
        </tr>
        <tr>
          <td>Yorum İşlemleri</td>
          <td
            ><code>POST /api/v1/comments</code> ve
            <code>PUT /api/v1/comments/&#123;hash&#125;</code></td
          >
          <td>5 istek</td>
          <td>60 saniye</td>
        </tr>
        <tr>
          <td>Giriş</td>
          <td><code>POST /api/v1/auth/login</code></td>
          <td>5 istek</td>
          <td>60 saniye</td>
        </tr>
        <tr>
          <td>Kayıt</td>
          <td><code>POST /api/v1/auth/register</code></td>
          <td>3 istek</td>
          <td>60 saniye</td>
        </tr>
        <tr>
          <td>Şifre Sıfırlama</td>
          <td
            ><code>password-reset</code>, <code>confirm-recovery</code>,
            <code>regenerate-recovery</code></td
          >
          <td>3 istek</td>
          <td>1 saat</td>
        </tr>
        <tr>
          <td>Menü Yükleme</td>
          <td><code>POST /api/v1/ingestion/submit</code>, <code>X-API-Key</code> bulunmadığında</td>
          <td>10 istek</td>
          <td>1 saat</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>İstemci Önceliği</h2>
  <p>
    Hız sınırlayıcı, aynı KYK WiFi veya CGNAT IP adresini paylaşan öğrencilerin birbirini
    engellemesini önlemek için istek sahibini şu öncelik sırasıyla anahtarlar:
  </p>
  <ol>
    <li>
      Geçerli bir JWT oturumu varsa sınır doğrudan kullanıcı kimliği üzerinden işletilir. İstemcide <code
        >kepce_token</code
      >
      çerezi ya da <code>Authorization: Bearer</code> başlığı bulunması yeterlidir.
    </li>
    <li>
      Oturum yoksa ancak istekte <code>X-Client-ID</code> başlığı gönderilmişse sınır, istemci IP
      adresi ve cihaz kimliği ikilisine uygulanır. <code>X-Client-ID</code>
      değeri en fazla 64 karakter uzunluğunda olabilir.
    </li>
    <li>Yukarıdakilerin hiçbiri yoksa sınır doğrudan istemci IP adresine uygulanır.</li>
  </ol>

  <h2>429 Yanıt Yapısı</h2>
  <p>
    Hız sınırı aşıldığında sunucu <code>429 Too Many Requests</code> durum koduyla birlikte
    <code>Retry-After</code> ve <code>X-Developer-Portal</code> başlıklarını döndürür:
  </p>
  <pre data-lang="json" data-output="true"><code
      >&#123;
  "error": "too_many_requests",
  "retry_after_seconds": 12,
  "message": "Hız sınırını aştınız. Lütfen 12 saniye sonra tekrar deneyin.",
  "developer_portal": "https://kepce.org/gelistirici",
  "rehber": "Otomatik veri çekimi veya botlar için lütfen https://kepce.org/gelistirici üzerinden ücretsiz API anahtarı kullanınız."
&#125;</code
    ></pre>
  <p>
    İstemciler <code>retry_after_seconds</code> alanındaki veya <code>Retry-After</code> HTTP başlığındaki
    süre dolmadan yeni istek göndermemelidir.
  </p>

  <h2>API Anahtarları</h2>
  <p>
    Düzenli veri çeken uygulamalar <a href="/gelistirici">Geliştirici Portalı</a> üzerinden proje
    oluşturarak <code>kp_live_</code> önekli 40 karakterlik API anahtarı alabilir. Anahtar
    isteklerde
    <code>X-API-Key</code> başlığıyla gönderilir:
  </p>
  <pre data-lang="bash"><code
      >curl -s -H "X-API-Key: kp_live_0123456789abcdef0123456789abcdef" \
  -H "User-Agent: KampusBot/1.0 - iletisim@ornek.com" \
  "https://kepce.org/api/v1/menus?city=ankara&amp;date=today"</code
    ></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Hesap Katmanı</th>
          <th>Günlük İstek Kotası</th>
          <th>Özellikler</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>free</code> (varsayılan)</td>
          <td>2.500 istek / gün</td>
          <td
            >Tüm açık menü uç noktaları ve <code>/api/v1/ingestion/submit</code> saatlik limit muafiyeti.</td
          >
        </tr>
        <tr>
          <td><code>ticari</code></td>
          <td>100.000 istek / gün</td>
          <td>Yüksek hacimli entegrasyonlar ve kampüs uygulamaları.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Önbellekleme İlkeleri</h2>
  <p>
    KYK yurt menüleri çoğunlukla ay başında açıklanır ve gün içinde nadiren değişir. Her kullanıcı
    etkileşiminde Kepçe sunucularına istek atmak yerine yanıtları yerel veritabanında veya bellekte
    saklamak gerekir.
  </p>
  <ul>
    <li>
      Aylık veya haftalık menü takvimi sunan botlar, veriyi <code>/api/v1/menus/range</code> uç noktasıyla
      tek seferde çekip yerel olarak önbelleklemelidir.
    </li>
    <li>
      Şehirlerde yeni bir menü yayınlanıp yayınlanmadığını denetlemek için tüm şehirleri tek tek
      taramak yerine <code>GET /api/v1/public/menus/latest-by-city</code> uç noktası kullanılmalıdır.
    </li>
  </ul>

  <h2>Kaynak Belirtme</h2>
  <p>
    Menü verilerinin kullanıldığı web sayfalarında, mobil uygulamalarda veya bot çıktılarında kaynak
    olarak <strong>kepce.org</strong> açıkça belirtilmelidir.
  </p>
</ContentPage>
