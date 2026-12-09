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
        name: 'Kepçe Açık API | Kepçe',
        description:
          'Kepçe açık REST API servisi: anahtarsız menü, şehir, fiyatlandırma ve istatistik uç noktaları, oran sınırları ve kullanım kuralları.',
        inLanguage: 'tr-TR'
      },
      {
        '@type': 'WebAPI',
        name: 'Kepçe Açık API',
        description:
          'KYK yurt yemekhane menüleri, fiyatlandırma ve topluluk verileri açık JSON REST API servisi',
        documentation: 'https://kepce.org/api',
        termsOfService: 'https://kepce.org/kullanim-kosullari',
        provider: { '@type': 'Organization', name: 'Kepçe', url: 'https://kepce.org/' }
      }
    ]
  };
</script>

<Seo
  title="Kepçe Açık API | Kepçe"
  description="Kepçe açık REST API servisi: anahtarsız menü, şehir, fiyatlandırma ve istatistik uç noktaları, oran sınırları ve kullanım kuralları."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api"
  schema={apiSchema}
/>

<ContentPage title="Kepçe Açık API" dateLabel="Son güncelleme: 9 Aralık 2026">
  <p>
    Kepçe REST API, Türkiye genelindeki KYK yurtlarında çıkan günlük tabldot menülerini, yemek
    puanlarını ve şehir kapsamını standart JSON biçiminde sunar. Okuma uç noktaları tamamen
    anahtarsızdır.
  </p>

  <h2>Kök Adres ve Saat Dilimi</h2>
  <pre data-lang="http"><code>https://kepce.org/api/v1</code></pre>
  <p>
    Tüm tarih hesaplamaları <code>Europe/Istanbul</code> (UTC+3) saat dilimine göre yapılır.
    <code>date=today</code> parametresi Türkiye yerel gününü esas alır.
  </p>

  <h2>Hızlı Başlangıç</h2>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: Uygulamam/1.0 (+https://ornek.com)" \
  "https://kepce.org/api/v1/menus?city=istanbul&amp;date=today"</code
    ></pre>

  <h2>Temel Açık Uç Noktalar</h2>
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
          <td><code>GET /api/v1/menus/dates?city=istanbul</code></td>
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
          <td><code>GET /api/v1/pricing/current?city=istanbul</code></td>
          <td>Aktif dönem yemekhane tavan fiyat tarifesini döner (Temmuz-Ağustos hariç).</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/statistics/overview</code></td>
          <td>Topluluk beğeni, yorum ve yemek sıralamalarını döner.</td>
        </tr>
        <tr>
          <td><code>GET /api/v1/status</code></td>
          <td>Sistem sağlık durumunu ve aktif olay kayıtlarını döner.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Oran Sınırı, Kimlik ve Atıf Kuralları</h2>
  <ul>
    <li>
      <strong>Doğrulanabilir İstemci (30 istek / saat):</strong> <code>User-Agent</code>
      başlığında iletişim e-postası (<code>@</code>) veya proje URL'si (<code>https://...</code>)
      taşıyan bot ve uygulamalar saatte 30 isteğe kadar sorgu atabilir.
    </li>
    <li>
      <strong>Kimliksiz İstemci (6 istek / saat):</strong> İletişim bilgisi içermeyen genel
      <code>User-Agent</code> (örn. çıplak <code>curl</code> veya tarayıcı taklidi) istekleri saatte 6
      istekle sınırlandırılır.
    </li>
    <li>
      <strong>Zorunlu Atıf:</strong> Her açık uç nokta yanıtında
      <code>X-Attribution-Required: https://kepce.org</code> başlığı ve veri içinde kaynak alanı
      döner. Verileri kullanan dış projelerin görünür biçimde <code>kepce.org</code> kaynağına bağlantı
      vermesi zorunludur.
    </li>
    <li>
      <strong>Eski Takma Yollar (308 -&gt; 410):</strong> Eski <code>/api/v1/cities*</code> ve
      <code>/api/v1/public/menus/&#123;months,days,index,today/:city,:id&#125;</code> yolları 1
      Şubat 2027 tarihine kadar <code>308 Permanent Redirect</code> ve
      <code>Deprecation</code> / <code>Sunset</code> başlıklarıyla kanonik yollara aktarılır,
      ardından <code>410 Gone</code> yanıtına geçer.
    </li>
  </ul>

  <h2>Önbellekleme ve Hata Biçimi</h2>
  <p>
    Açık yanıtlar SHA-256 <code>ETag</code> ve <code>Cache-Control: public, max-age=1800</code>
    başlıklarıyla döner. Değişmeyen verilerde <code>If-None-Match</code> ile
    <code>304 Not Modified</code> alınabilir. Hatalar standart
    <code>&#123; "error": "..." &#125;</code> JSON gövdesiyle iletilir.
  </p>
</ContentPage>
