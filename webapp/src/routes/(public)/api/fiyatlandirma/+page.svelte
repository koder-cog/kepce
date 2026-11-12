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
            name: 'Fiyatlandırma',
            item: 'https://kepce.org/api/fiyatlandirma'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/fiyatlandirma#webpage',
        url: 'https://kepce.org/api/fiyatlandirma',
        name: 'Fiyatlandırma | Kepçe API',
        description:
          'KYK yurt yemekhanelerinde uygulanan tavan fiyat tarifeleri, yemek fiyatlandırma kuralları ve nöbetçi yurt dönemi bilgileri.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Fiyatlandırma | Kepçe API"
  description="KYK yurt yemekhanelerinde uygulanan tavan fiyat tarifeleri, yemek fiyatlandırma kuralları ve nöbetçi yurt dönemi bilgileri."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/fiyatlandirma"
  {schema}
/>

<ContentPage title="Fiyatlandırma" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    KYK yurt yemekhanelerinde geçerli olan il bazlı resmi tavan fiyat tarifeleri ve porsiyon
    gramajları bu uç noktadan sorgulanır.
  </p>

  <h2>Uç Noktalar</h2>

  <h3>1. Şehir Bazlı Tavan Fiyat Tarifesi</h3>
  <p>
    Belirtilen şehir için aktif dönemdeki kahvaltı, öğle ve akşam yemeği kategori birim fiyatlarını
    döner. Şehir parametresi olarak <code>slug</code> veya plaka numarası verilebilir. Yanıt 3600 saniye
    boyunca önbelleklenir.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/public/pricing/&#123;city&#125;</code
    ></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Parametre</th>
          <th>Konum</th>
          <th>Tip</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>city</code></td>
          <td>Path</td>
          <td>string | int</td>
          <td
            >Şehir slug kodu ya da plaka numarası, örneğin <code>istanbul</code> veya
            <code>34</code>.</td
          >
        </tr>
      </tbody>
    </table>
  </div>

  <p>Örnek istek:</p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: OrnekBot/1.0 - bilgi@ornek.com" \
  "https://kepce.org/api/v1/public/pricing/istanbul"</code
    ></pre>

  <p>Örnek JSON çıktısı:</p>
  <pre data-lang="json" data-output="true"><code
      >&#123;
  "city_slug": "istanbul",
  "period_start": "2026-09-14",
  "period_end": "2027-06-30",
  "is_off_season": false,
  "breakfast": [
    &#123;
      "category_name": "İÇECEKLER",
      "portion_amount": "1 bardak",
      "price": 10.0
    &#125;,
    &#123;
      "category_name": "SICAKLAR",
      "portion_amount": "1 porsiyon",
      "price": 35.0
    &#125;
  ],
  "dinner": [
    &#123;
      "category_name": "ANA YEMEKLER",
      "portion_amount": "200 gr",
      "price": 75.0
    &#125;,
    &#123;
      "category_name": "ÇORBALAR",
      "portion_amount": "200 gr",
      "price": 20.0
    &#125;,
    &#123;
      "category_name": "TATLI VE MEYVELER",
      "portion_amount": "1 porsiyon",
      "price": 25.0
    &#125;,
    &#123;
      "category_name": "YARDIMCI YEMEKLER",
      "portion_amount": "200 gr",
      "price": 30.0
    &#125;
  ],
  "lunch": []
&#125;</code
    ></pre>

  <h2>Fiyat Eşleştirme</h2>
  <p>
    Menü uç noktalarında her bir yemek için döndürülen <code>price</code> ve <code>amount</code>
    değerleri, ilin aktif fiyat tarifesi üzerinden şu sırayla eşleştirilir:
  </p>
  <ol>
    <li>Yemeğin tam adı menü öğünündeki özel fiyat listesinde aranır.</li>
    <li>Özel fiyat yoksa yemeğin kategorisi tavan fiyat tarifesiyle eşleştirilir.</li>
    <li>
      Şehrin fiyat dönemi tanımlı değilse veya menü tarihi tarife dönemi dışındaysa
      <code>price</code> alanı <code>null</code> döner.
    </li>
  </ol>

  <h2>Yaz Dönemi Kuralları</h2>
  <p>
    KYK yurtları Temmuz ve Ağustos aylarında kapalıdır veya nöbetçi yurt statüsünde hizmet verir.
    Eylül ayında ise akademik açılış gününe kadar nöbetçi yurt düzeni devam eder.
  </p>
  <ul>
    <li>
      Temmuz ve Ağustos aylarında <code>is_off_season</code> alanı <code>true</code> döner.
    </li>
    <li>Eylül ayında resmi açılış gününden önceki tarihler sezon dışı sayılır.</li>
    <li>
      Sezon dışı tarihlerde menü sorgularındaki tekil yemek fiyatları yanıltıcı olmaması için
      gizlenir.
    </li>
  </ul>

  <h2>Veri Modeli</h2>
  <p>Yanıt nesnesi şu alanları içerir:</p>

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
          <td><code>city_slug</code></td>
          <td>string</td>
          <td>Tarifenin geçerli olduğu şehir kodu.</td>
        </tr>
        <tr>
          <td><code>period_start</code></td>
          <td>string</td>
          <td><code>YYYY-MM-DD</code> formatında tarife döneminin başlangıç tarihi.</td>
        </tr>
        <tr>
          <td><code>period_end</code></td>
          <td>string</td>
          <td><code>YYYY-MM-DD</code> formatında tarife döneminin bitiş tarihi.</td>
        </tr>
        <tr>
          <td><code>is_off_season</code></td>
          <td>boolean</td>
          <td>Sorgu anının nöbetçi yurt veya yaz tatili dönemine denk gelip gelmediği.</td>
        </tr>
        <tr>
          <td><code>breakfast</code></td>
          <td>object[]</td>
          <td>Kahvaltı kategorileri için alfabetik birim tavan fiyat listesi.</td>
        </tr>
        <tr>
          <td><code>dinner</code></td>
          <td>object[]</td>
          <td>Akşam yemeği kategorileri için alfabetik birim tavan fiyat listesi.</td>
        </tr>
        <tr>
          <td><code>lunch</code></td>
          <td>object[]</td>
          <td>Öğle yemeği kategorileri için birim tavan fiyat listesi.</td>
        </tr>
      </tbody>
    </table>
  </div>
</ContentPage>
