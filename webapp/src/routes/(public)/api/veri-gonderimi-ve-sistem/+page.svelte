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
            name: 'Veri Gönderimi',
            item: 'https://kepce.org/api/veri-gonderimi-ve-sistem'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/veri-gonderimi-ve-sistem#webpage',
        url: 'https://kepce.org/api/veri-gonderimi-ve-sistem',
        name: 'Veri Gönderimi | Kepçe API',
        description:
          'Topluluk menü yükleme, bildirim abonelikleri, dinamik paylaşım görselleri ve sistem sağlığı uç noktaları.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Veri Gönderimi | Kepçe API"
  description="Topluluk menü yükleme, bildirim abonelikleri, dinamik paylaşım görselleri ve sistem sağlığı uç noktaları."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/veri-gonderimi-ve-sistem"
  {schema}
/>

<ContentPage title="Veri Gönderimi" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kepçe platformuna menü dosyası yükleme, içerik/hata raporlama, Web Push bildirim abonelikleri,
    dinamik Open Graph kart üretimi ve kriptografik sistem bütünlüğü sorguları bu uç noktalardan
    yürütülür.
  </p>

  <h2>1. Menü Gönderimi</h2>
  <p>
    Kullanıcılar ve geliştiriciler yurt yemekhane listelerinin fotoğraf, PDF veya Excel dosyalarını
    <code>multipart/form-data</code> formatında gönderebilir. Uç nokta anonim gönderime, JWT
    oturumuna ve <code>X-API-Key</code> başlığına açıktır.
  </p>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/ingestion/submit</code></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Form Alanı</th>
          <th>Tip</th>
          <th>Zorunlu</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>city_slug</code></td>
          <td>string</td>
          <td>Evet</td>
          <td>Menünün ait olduğu şehir kodu, örneğin <code>istanbul</code>.</td>
        </tr>
        <tr>
          <td><code>files</code></td>
          <td>File[]</td>
          <td>Evet</td>
          <td
            >En az 1, en fazla 5 dosya. Dosya başına üst sınır 20 MB, toplam istek sınırı 50 MB.</td
          >
        </tr>
        <tr>
          <td><code>year</code></td>
          <td>integer</td>
          <td>Hayır</td>
          <td
            >2026 ile gelecek ayın yılı arasında menü yılı. Boş bırakıldığında güncel yıl alınır.</td
          >
        </tr>
        <tr>
          <td><code>month</code></td>
          <td>integer</td>
          <td>Hayır</td>
          <td>1 ile 12 arasında menü ayı. Boş bırakıldığında güncel ay alınır.</td>
        </tr>
        <tr>
          <td><code>notes</code></td>
          <td>string</td>
          <td>Hayır</td>
          <td>En fazla 1000 karakterden oluşan yurt adı veya ek açıklama notu.</td>
        </tr>
        <tr>
          <td><code>on_behalf_of</code></td>
          <td>string</td>
          <td>Hayır</td>
          <td
            >Yalnızca Admin rolündeki kullanıcılar başka bir rumuz veya UUID adına vekaleten
            gönderim yapabilir.</td
          >
        </tr>
      </tbody>
    </table>
  </div>

  <h3>Dosya Formatları ve Doğrulama</h3>
  <p>
    Sunucu, yüklenen dosyaları MIME tipi ve dosya başlık imzalarıyla doğrular. Desteklenen
    formatlar: PNG, JPG, WebP, PDF, Excel (.xlsx, .xls).
  </p>
  <p>
    Gelen dosyalar moderatör onayına kadar beklemede tutulur ve onaylandıktan sonra menü çizelgesine
    işlenir.
  </p>

  <h2>2. Raporlama</h2>
  <ul>
    <li>
      <code>POST /api/v1/reports</code>: Yorum, menü, bot yorumu veya kullanıcı şikayeti oluşturur.
      Gövde şeması:
      <code
        >&#123;"target_type": "comment" | "menu" | "bot" | "user", "target_id": "...", "reason":
        "...", "description": "..."&#125;</code
      >.
      <code>reason</code> alanı <code>other</code>, <code>bot_other</code> ya da <code>Diğer</code>
      seçildiğinde <code>description</code> zorunludur.
    </li>
    <li>
      <code>POST /api/v1/public/contact</code>: İletişim ve hata bildirim formu gönderir. Gövde
      şeması:
      <code
        >&#123;"email": "iletisim@ornek.com", "report_type": "oneri", "subject": "...",
        "description": "..."&#125;</code
      >
      Konu 3 ile 150 karakter, mesaj 10 ile 2000 karakter arasında olmalıdır.
    </li>
  </ul>

  <h2>3. Web Push Bildirimleri</h2>
  <p>
    Tarayıcıların VAPID tabanlı sabah kahvaltısı ve akşam yemeği bildirimlerine abone olması için
    aşağıdaki uç noktalar kullanılır:
  </p>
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
          <td><code>GET /api/v1/public/push/vapid-public-key</code></td>
          <td>Sunucunun ECDSA P-256 sıkıştırılmamış Base64URL VAPID açık anahtarını döner.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/public/push/subscribe</code></td>
          <td
            ><code>endpoint</code>, <code>keys.p256dh</code>, <code>keys.auth</code> ile
            <code>city_id</code> ve öğün bildirim saatlerini kaydeder ya da günceller.</td
          >
        </tr>
        <tr>
          <td><code>POST /api/v1/public/push/unsubscribe</code></td>
          <td><code>&#123;"endpoint": "..."&#125;</code> ile cihaz aboneliğini siler.</td>
        </tr>
        <tr>
          <td><code>POST /api/v1/public/push/test</code></td>
          <td
            ><code>&#123;"endpoint": "..."&#125;</code> ile cihaza anlık doğrulama bildirimi gönderir.</td
          >
        </tr>
      </tbody>
    </table>
  </div>

  <h2>4. Dinamik Open Graph Görsel Motoru</h2>
  <p>
    Sosyal medya paylaşımları için gömülü Paytone One ve Public Sans yazı tipleriyle 1200x630
    boyutunda PNG üreten uç noktalardır:
  </p>
  <ul>
    <li>
      <code>GET /api/v1/public/og/menu/&#123;id&#125;</code>: Tekil öğün kartı. Yemek çeşidi ve
      kalori aralığı yer alır.
    </li>
    <li>
      <code>GET /api/v1/public/og/city/&#123;city_slug&#125;</code>: Şehrin bugünkü toplam yemek ve
      kalori kartı.
    </li>
    <li>
      <code>GET /api/v1/public/og/thread/&#123;thread_id&#125;</code>: Yorum tartışma akışı kartı.
    </li>
    <li>
      <code>GET /api/v1/public/og/biri/&#123;username&#125;</code>: Kullanıcı profil ve karma kartı.
    </li>
    <li>
      <code>GET /api/v1/public/og/page/&#123;page_slug&#125;</code>: Statik sayfa kartları döner.
      Örneğin <code>rehber</code>, <code>hakkinda</code>, <code>sss</code>,
      <code>menu-gonder</code>, <code>iletisim</code>, <code>rss</code>, <code>istatistikler</code>,
      <code>arsiv</code>, <code>gelistirici</code> ya da <code>durum</code> değerleri alabilir.
    </li>
    <li>
      <code>GET /api/v1/public/og/tepsi?title=...&amp;sub1=...&amp;sub2=...</code>: KYK Tepsi
      Simülatörü dinamik paylaşım kartı.
    </li>
  </ul>

  <h2>5. Sistem Sağlığı</h2>
  <p>
    Kepçe üzerindeki onaylı menüler şehir ve öğün bazında birbirine SHA-256 özetleriyle bağlanır.
    Sistemin çalışma durumunu ve kriptografik parmak izini denetlemek için şu uç noktalar
    kullanılır:
  </p>
  <ul>
    <li>
      <code>GET /api/v1/system/health</code>: Sistemin sağlık durumunu, tüm şehir ve öğün zincir
      uçlarının birleşik SHA-256 özetini, düğüm sayılarını ve zincir başı özetlerini döner.
    </li>
    <li>
      <code>GET /api/v1/system/status</code>: Genel çalışma durumunu, son menü aktivite zamanını ve
      sistem olaylarını döner.
    </li>
    <li>
      <code>GET /api/v1/system/status/history</code>: API sunucusu, veritabanı ve bot bileşenlerinin
      son 90 günlük çalışma geçmişini döner.
    </li>
  </ul>
</ContentPage>
