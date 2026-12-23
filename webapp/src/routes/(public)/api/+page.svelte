<script>
  import ContentPage from '#lib/components/layout/ContentPage.svelte';
  import Seo from '#lib/components/ui/Seo.svelte';

  const apiSchema = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'BreadcrumbList',
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: 'Ana Sayfa', item: 'https://kepce.org/' },
          { '@type': 'ListItem', position: 2, name: 'API', item: 'https://kepce.org/api' }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api#webpage',
        url: 'https://kepce.org/api',
        name: 'API | Kepçe',
        description: 'Kepçe REST API uç noktaları, oran sınırları, atıf ve kullanım kuralları.',
        inLanguage: 'tr-TR'
      },
      {
        '@type': 'WebAPI',
        name: 'Kepçe API',
        description:
          'KYK yurt yemekhane menüleri, fiyatlandırma ve şehir verileri JSON REST API servisi',
        documentation: 'https://kepce.org/api',
        termsOfService: 'https://kepce.org/kullanim-kosullari',
        provider: { '@type': 'Organization', name: 'Kepçe', url: 'https://kepce.org/' }
      }
    ]
  };
</script>

<Seo
  title="API | Kepçe"
  description="Kepçe REST API uç noktaları, oran sınırları, atıf ve kullanım kuralları."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api"
  schema={apiSchema}
/>

<ContentPage title="Kepçe API" dateLabel="Son güncelleme: 23 Aralık 2026">
  <p>
    Kepçe API günlük KYK yurt menülerini, yemek kalori ve fiyat bilgilerini ve şehir listesini JSON
    olarak döner. Okuma uç noktaları anahtar gerektirmez.
  </p>

  <h2>Kök Adres</h2>
  <pre data-lang="http"><code>https://kepce.org/api/v1</code></pre>
  <p>
    Tarih hesaplamaları Europe/Istanbul (UTC+3) saat dilimine göre yapılır.
    <code>date=today</code> Türkiye yerel gününü esas alır.
  </p>

  <h2>Hızlı Başlangıç</h2>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: Uygulamam/1.0 (+https://ornek.com)" \
  "https://kepce.org/api/v1/menus?city=istanbul&amp;date=today"</code
    ></pre>

  <pre data-lang="json" data-output="true"><code
      >[
  &#123;
    "id": 1420,
    "city_slug": "istanbul",
    "serve_date": "2026-12-23",
    "meal_type": "dinner",
    "items": [
      &#123; "name": "Mercimek Çorbası", "calories": 150, "price": 30.0 &#125;
    ]
  &#125;
]</code
    ></pre>

  <h2>Temel Uç Noktalar</h2>
  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Yol</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>GET /api/v1/menus?city=istanbul&amp;date=today</code></td>
          <td>Belirtilen şehir ve tarih için onaylı kahvaltı ve akşam menülerini döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/menus/&#123;id&#125;</code></td>
          <td>Tekil menünün yemek, kalori, tahmini fiyat ve yorum detaylarını döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/menus/days?city=istanbul</code></td>
          <td>Şehir veya tüm sistem için menüsü bulunan yıl ve gün dizinini döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/public/cities</code></td>
          <td>81 ilin slug, ad ve aktif durum bilgisini döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/public/menus/latest-by-city</code></td>
          <td>Her ilin onaylı son menü tarihini döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/public/pricing/istanbul</code></td>
          <td>Aktif dönem yemekhane tavan fiyat tarifesini döner (Temmuz-Ağustos hariç).</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/statistics/top-dishes</code></td>
          <td>En çok beğenilen yemek sıralamalarını döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/system/status</code></td>
          <td>Sistem sağlık durumunu ve aktif olay kayıtlarını döner.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Oran Sınırı ve Kullanım Kuralları</h2>
  <p>
    <code>User-Agent</code> başlığında iletişim e-postası veya proje adresi taşıyan istemciler saatte
    30 istek atabilir. Kimlik bilgisi içermeyen genel istekler (çıplak curl veya tarayıcı taklidi gibi)
    saatte 6 istekle sınırlandırılır.
  </p>
  <p>
    Ticari olmayan projeler (botlar, mobil uygulamalar, web araçları vb.) hız sınırlarına uymak ve
    görünür biçimde <a href="https://kepce.org">kepce.org</a> bağlantısı vermek şartıyla menü uç
    noktalarını izin almadan kullanabilir. Her yanıtta
    <code>X-Attribution-Required: https://kepce.org</code> başlığı ve veri içinde kaynak alanı döner.
    Reklam geliri, ücretli abonelik veya ticari bir ürünün parçası olarak kullanım için önceden yazılı
    izin gerekir. Kullanıcı yorumları silme hakkı gereği üçüncü taraf mecralarda yeniden yayımlanamaz.
  </p>

  <h2>Önbellekleme ve Hata Biçimi</h2>
  <p>
    Yanıtlar SHA-256 ETag ve Cache-Control (public, max-age=1800) başlıklarıyla döner. Değişmeyen
    verilerde If-None-Match ile 304 alınabilir, hatalar <code>&#123; "error": "..." &#125;</code>
    biçiminde gelir.
  </p>
</ContentPage>
