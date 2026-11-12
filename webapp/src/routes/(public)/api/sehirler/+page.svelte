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
            name: 'Şehirler',
            item: 'https://kepce.org/api/sehirler'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/sehirler#webpage',
        url: 'https://kepce.org/api/sehirler',
        name: 'Şehirler | Kepçe API',
        description:
          'Sistemde takip edilen aktif KYK şehirlerinin listesi, çölyak menü desteği ve otomatik şehir tespiti.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Şehirler | Kepçe API"
  description="Sistemde takip edilen aktif KYK şehirlerinin listesi, çölyak menü desteği ve otomatik şehir tespiti."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/sehirler"
  {schema}
/>

<ContentPage title="Şehirler" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Sistemde onaylanmış menüsü bulunan şehirlerin listesi, çölyak menüsü durumu ve otomatik şehir
    tahmini bu uç noktalardan sağlanır.
  </p>

  <h2>Şehir Parametreleri</h2>
  <p>
    API genelinde şehir parametresi kabul eden tüm uç noktalarda küçük harfli şehir kodu (örneğin
    <code>istanbul</code> veya <code>eskisehir</code>) ya da il plaka kodu (örneğin <code>34</code>
    veya <code>26</code>) kullanılabilir.
  </p>

  <h2>Uç Noktalar</h2>

  <h3>1. Aktif Şehirler Listesi</h3>
  <p>
    Veritabanında en az bir onaylanmış menüsü ve yemek kaydı bulunan tüm şehirleri Türkçe alfabetik
    sırayla harf kurallarını gözeterek döndürür. Yanıt 3600 saniye, yani 1 saat boyunca
    önbelleklenir. Eski <code>/api/v1/cities</code> adresi bu uç noktaya
    <code>308 Permanent Redirect</code> ile yönlendirilir.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/public/cities</code></pre>

  <p>Örnek istek:</p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: OrnekBot/1.0 - bilgi@ornek.com" \
  "https://kepce.org/api/v1/public/cities"</code
    ></pre>

  <p>Örnek JSON çıktısı:</p>
  <pre data-lang="json" data-output="true"><code
      >[
  &#123;
    "id": 1,
    "name": "Adana",
    "slug": "adana",
    "has_celiac": true,
    "latest_menu_date": "2026-11-11"
  &#125;,
  &#123;
    "id": 6,
    "name": "Ankara",
    "slug": "ankara",
    "has_celiac": true,
    "latest_menu_date": "2026-11-11"
  &#125;,
  &#123;
    "id": 34,
    "name": "İstanbul",
    "slug": "istanbul",
    "has_celiac": true,
    "latest_menu_date": "2026-11-11"
  &#125;,
  &#123;
    "id": 35,
    "name": "İzmir",
    "slug": "izmir",
    "has_celiac": false,
    "latest_menu_date": "2026-11-11"
  &#125;
]</code
    ></pre>

  <h3>2. Otomatik Şehir Tespiti</h3>
  <p>
    İstemcinin GPS koordinatlarını talep etmeden, Cloudflare kenar ağının ilettiği
    <code>CF-IPCity</code> HTTP başlığını inceleyerek kullanıcının bulunduğu şehri tahmin eder.
    Başlık mevcut değilse veya eşleşen şehir bulunamazsa veritabanındaki ilk aktif şehri
    <code>fallback</code> kaynağı olarak döndürür.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/public/cities/detect</code></pre>

  <p>Örnek istek:</p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: OrnekBot/1.0 - bilgi@ornek.com" \
  "https://kepce.org/api/v1/public/cities/detect"</code
    ></pre>

  <p>Örnek JSON çıktısı:</p>
  <pre data-lang="json" data-output="true"><code
      >&#123;
  "city_slug": "istanbul",
  "city_name": "İstanbul",
  "source": "cloudflare"
&#125;</code
    ></pre>

  <h2>Veri Modeli</h2>
  <p>Şehir nesnesi şu alanları içerir:</p>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Alan</th>
          <th>Tip</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>id</code></td>
          <td>integer</td>
          <td>İlin 1 ile 81 arasındaki resmi plaka kodu ve veritabanı birincil anahtarı.</td>
        </tr>
        <tr>
          <td><code>name</code></td>
          <td>string</td>
          <td>İlin Türkçe adı.</td>
        </tr>
        <tr>
          <td><code>slug</code></td>
          <td>string</td>
          <td>URL yollarında ve sorgu parametrelerinde kullanılan küçük harfli ASCII şehir kodu.</td
          >
        </tr>
        <tr>
          <td><code>has_celiac</code></td>
          <td>boolean</td>
          <td
            >İldeki onaylı menülerde <code>ÇÖLYAK MENÜSÜ</code> başlığı ya da glutensiz yemek kaydı bulunup
            bulunmadığı.</td
          >
        </tr>
        <tr>
          <td><code>latest_menu_date</code></td>
          <td>string?</td>
          <td>Şehre ait onaylanmış en son menü tarihi, <code>YYYY-MM-DD</code> formatında döner.</td
          >
        </tr>
      </tbody>
    </table>
  </div>
</ContentPage>
