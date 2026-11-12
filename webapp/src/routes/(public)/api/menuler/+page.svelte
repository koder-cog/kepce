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
            name: 'Menüler',
            item: 'https://kepce.org/api/menuler'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/menuler#webpage',
        url: 'https://kepce.org/api/menuler',
        name: 'Menüler | Kepçe API',
        description:
          'KYK yurt yemekhane menüleri, tarih filtreleri, arşiv uç noktaları, menü oylama ve JSON veri modelleri.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Menüler | Kepçe API"
  description="KYK yurt yemekhane menüleri, tarih filtreleri, arşiv uç noktaları, menü oylama ve JSON veri modelleri."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/menuler"
  {schema}
/>

<ContentPage title="Menüler" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Türkiye genelindeki KYK yurtlarında sunulan onaylı tabldot menüleri, al-götür paketleri, çölyak
    seçenekleri, alternatif kaynak kayıtları ve kalori hesaplamaları bu uç noktalardan sorgulanır.
  </p>

  <h2>Uç Noktalar</h2>

  <h3>1. Filtreli Menü Listesi</h3>
  <p>
    Belirtilen şehir, tarih, yıl ya da ay ve diyet ölçütlerine uyan onaylı menü listesini döner.
    Menü durumu <code>approved</code> olarak filtrelenir. Şehir parametresi olarak URL uyumlu slug
    kodu, örneğin <code>istanbul</code> ya da sayısal plaka kodu, örneğin <code>34</code> verilebilir.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/menus</code></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Parametre</th>
          <th>Konum</th>
          <th>Tip</th>
          <th>Zorunlu</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>city</code></td>
          <td>Query</td>
          <td>string | int</td>
          <td>Hayır</td>
          <td
            >Şehir slug kodu veya plaka numarası, örneğin <code>ankara</code> ya da
            <code>6</code>.</td
          >
        </tr>
        <tr>
          <td><code>date</code></td>
          <td>Query</td>
          <td>string</td>
          <td>Hayır</td>
          <td
            ><code>today</code> veya <code>YYYY-MM-DD</code> biçiminde tarih, örneğin
            <code>2026-11-11</code>.</td
          >
        </tr>
        <tr>
          <td><code>dietary_type</code></td>
          <td>Query</td>
          <td>string</td>
          <td>Hayır</td>
          <td>Standart menü için <code>standard</code>, çölyak menüsü için <code>celiac</code>.</td>
        </tr>
        <tr>
          <td><code>year</code></td>
          <td>Query</td>
          <td>integer</td>
          <td>Hayır</td>
          <td
            >Aylık filtreleme için yıl değeri. <code>date</code> verilmemişse <code>month</code> ile birlikte
            çalışır.</td
          >
        </tr>
        <tr>
          <td><code>month</code></td>
          <td>Query</td>
          <td>integer</td>
          <td>Hayır</td>
          <td>Aylık filtreleme için 1 ile 12 arasında ay numarası.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <p>Örnek istek:</p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: OrnekBot/1.0 - bilgi@ornek.com" \
  "https://kepce.org/api/v1/menus?city=ankara&amp;date=today"</code
    ></pre>

  <h3>2. Günün Menüleri</h3>
  <p>
    Doğrudan bugünün menülerini çekmek için aşağıdaki üç yoldan biri kullanılabilir.
    <code>/api/v1/menus/today</code> uç noktası tarih verilmezse varsayılan olarak Türkiye saatine göre
    bugünü alır.
  </p>
  <pre data-lang="http"><code
      >GET https://kepce.org/api/v1/menus/today?city=izmir
GET https://kepce.org/api/v1/menus/today/&#123;city&#125;
GET https://kepce.org/api/v1/public/menus/today/&#123;city&#125;</code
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
          <td>Path / Query</td>
          <td>string | int</td>
          <td
            >Şehir slug değeri veya plaka numarası, örneğin <code>izmir</code> ya da
            <code>35</code>.</td
          >
        </tr>
        <tr>
          <td><code>dietary_type</code></td>
          <td>Query</td>
          <td>string</td>
          <td>İsteğe bağlı. <code>standard</code> veya <code>celiac</code>.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h3>3. Tarih Aralığı Menü Sorgusu</h3>
  <p>
    Belirli bir şehir için başlangıç ve bitiş dahil olmak üzere iki tarih arasındaki tüm onaylı
    menüleri tek seferde döndürür. Sorgulanabilecek tarih aralığı en fazla <strong>31 gün</strong> olabilir.
    Bitiş tarihi geçmişte kalan sorgular 3600 saniye, güncel/gelecek tarihleri kapsayan sorgular 300 saniye
    önbelleklenir.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/menus/range</code></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Parametre</th>
          <th>Tip</th>
          <th>Zorunlu</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>city</code></td>
          <td>string | int</td>
          <td>Evet</td>
          <td
            >Şehir slug değeri veya plaka numarası, örneğin <code>eskisehir</code> ya da
            <code>26</code>.</td
          >
        </tr>
        <tr>
          <td><code>start_date</code></td>
          <td>string</td>
          <td>Evet</td>
          <td><code>YYYY-MM-DD</code> formatında başlangıç tarihi.</td>
        </tr>
        <tr>
          <td><code>end_date</code></td>
          <td>string</td>
          <td>Evet</td>
          <td
            ><code>YYYY-MM-DD</code> formatında bitiş tarihi. <code>start_date</code> değerinden küçük
            olamaz.</td
          >
        </tr>
        <tr>
          <td><code>dietary_type</code></td>
          <td>string</td>
          <td>Hayır</td>
          <td><code>standard</code> veya <code>celiac</code>.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <p>Örnek istek:</p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: OrnekBot/1.0 - bilgi@ornek.com" \
  "https://kepce.org/api/v1/menus/range?city=eskisehir&amp;start_date=2026-11-01&amp;end_date=2026-11-30"</code
    ></pre>

  <h3>4. Menü Detayı</h3>
  <p>
    Sayısal kimliği bilinen tek bir öğünün tüm yemeklerini, al-götür paketlerini ve oy
    istatistiklerini döner. Hem ana yönlendirici hem de <code>public</code> ad alanı altında açıktır:
  </p>
  <pre data-lang="http"><code
      >GET https://kepce.org/api/v1/menus/&#123;menu_id&#125;
GET https://kepce.org/api/v1/public/menus/&#123;id&#125;</code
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
          <td><code>menu_id</code> / <code>id</code></td>
          <td>Path</td>
          <td>integer</td>
          <td>Menünün veritabanındaki tekil kimlik numarası.</td>
        </tr>
        <tr>
          <td><code>dietary_type</code></td>
          <td>Query</td>
          <td>string</td>
          <td>İsteğe bağlı. <code>standard</code> veya <code>celiac</code>.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h3>5. Son Menü Tarihleri</h3>
  <p>
    Sistemde onaylı menüsü bulunan tüm şehirlerin en son menü tarihlerini bugünü aşmayacak şekilde
    tek bir anahtar-değer sözlüğü olarak döndürür.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/public/menus/latest-by-city</code></pre>
  <pre data-lang="json" data-output="true"><code
      >&#123;
  "adana": "2026-11-11",
  "ankara": "2026-11-11",
  "istanbul": "2026-11-11",
  "izmir": "2026-11-11"
&#125;</code
    ></pre>

  <h3>6. Arşiv Uç Noktaları</h3>
  <p>
    Arşiv sayfalarını, takvim bileşenlerini ve arama motoru site haritalarını N+1 sorgu maliyeti
    olmadan beslemek için aşağıdaki hafif uç noktalar kullanılır:
  </p>
  <ul>
    <li>
      <code>GET /api/v1/menus/archive/years?city=istanbul</code>: Belirtilen şehir ya da tüm Türkiye
      için onaylı menü kaydı bulunan yılları azalan sırada döndürür. Örneğin
      <code>[2026, 2025]</code> listesi döner.
    </li>
    <li>
      <code>GET /api/v1/menus/archive/highlights?limit=4</code>: Rastgele seçilen aktif şehirlerin
      en son menü yıl ve ay bilgilerini döndürür. Yanıtta <code>city_slug</code>,
      <code>city_name</code>
      ile <code>year</code> ve <code>month</code> alanları yer alır. <code>limit</code> parametresi 1
      ile 12 arasında sınırlandırılır.
    </li>
    <li>
      <code>GET /api/v1/public/menus/months</code>: Onaylı menü bulunan tüm ayları
      <code>["2026-11", "2026-10", ...]</code> biçiminde listeler.
    </li>
    <li>
      <code>GET /api/v1/public/menus/index?month=2026-11</code>: Belirtilen aydaki tüm onaylı
      menülerin yalnızca <code>id</code> ve <code>serve_date</code> alanlarını döndürür.
    </li>
    <li>
      <code>GET /api/v1/public/menus/days?month=2026-11</code>: Belirtilen ayda menüsü olan tekil
      <code>&#123;"city_slug": "...", "date": "YYYY-MM-DD"&#125;</code> çiftlerini döndürür.
    </li>
  </ul>

  <h3>7. Menü Oylama</h3>
  <p>
    Kurtarma anahtarını doğrulamış ve <code>is_verified = true</code> durumundaki kullanıcılar bir
    öğünü olumlu veya olumsuz oylayabilir. Menüye verilen oy, o menüdeki tüm yemeklere otomatik
    olarak
    <code>is_explicit = false</code> değeriyle dolaylı şekilde yayılır. Kullanıcının ilgili yemekte
    <code>is_explicit = true</code> şeklinde özel bir tabldot oyu varsa o tercih korunur ve ezilmez.
  </p>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/menus/&#123;menu_id&#125;/vote</code
    ></pre>
  <pre data-lang="json"><code
      >&#123;
  "sentiment": "positive"
&#125;</code
    ></pre>
  <p>
    <code>sentiment</code> alanı <code>positive</code> ile <code>negative</code> ya da oyu geri
    çekmek için <code>neutral</code> değerini alır.
  </p>

  <h2>Veri Modelleri</h2>

  <h3>Menü Veri Modeli</h3>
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
          <td>Menü tekil kimlik numarası.</td>
        </tr>
        <tr>
          <td><code>city_name</code></td>
          <td>string</td>
          <td>Şehrin Türkçe adı.</td>
        </tr>
        <tr>
          <td><code>city_slug</code></td>
          <td>string</td>
          <td>URL uyumlu şehir kodu.</td>
        </tr>
        <tr>
          <td><code>serve_date</code></td>
          <td>string</td>
          <td><code>YYYY-MM-DD</code> biçiminde servis tarihi.</td>
        </tr>
        <tr>
          <td><code>meal_type</code></td>
          <td>string</td>
          <td><code>breakfast</code>, <code>lunch</code> ya da <code>dinner</code>.</td>
        </tr>
        <tr>
          <td><code>source_type</code></td>
          <td>string</td>
          <td
            >Veri kaynağı kodu, örneğin <code>kykyemek</code>, <code>kullanici</code> ya da
            <code>kepce-admin</code>.</td
          >
        </tr>
        <tr>
          <td><code>status</code></td>
          <td>string</td>
          <td>Açık uç noktalarda her zaman <code>approved</code> döner.</td>
        </tr>
        <tr>
          <td><code>bot_commentary</code></td>
          <td>string?</td>
          <td>Kepçe Bot tarafından üretilen günlük menü yorumu, JSON ya da düz metin.</td>
        </tr>
        <tr>
          <td><code>notice</code></td>
          <td>string?</td>
          <td>Moderatörler tarafından eklenen duyuru veya uyarı notu.</td>
        </tr>
        <tr>
          <td><code>items</code></td>
          <td>object[]</td>
          <td>Menüdeki standart yemeklerin sıralı listesi.</td>
        </tr>
        <tr>
          <td><code>takeaways</code></td>
          <td>object[]?</td>
          <td>Al-götür paket menüleri. Boş olduğunda serileştirilmez.</td>
        </tr>
        <tr>
          <td><code>alternatives</code></td>
          <td>object[]?</td>
          <td
            >Aynı öğün için farklı kaynaklardan gelen alternatif menü kayıtları. Boş olduğunda
            serileştirilmez.</td
          >
        </tr>
        <tr>
          <td><code>comment_count</code></td>
          <td>integer</td>
          <td>Menüye yapılmış silinmemiş yorum sayısı.</td>
        </tr>
        <tr>
          <td><code>rating_sum</code></td>
          <td>integer</td>
          <td
            >Menü oylarının net toplamı. Pozitif oylar artı bir, negatif oylar eksi bir
            değerindedir.</td
          >
        </tr>
        <tr>
          <td><code>vote_count</code></td>
          <td>integer</td>
          <td>Menüye verilen toplam oy sayısı.</td>
        </tr>
        <tr>
          <td><code>my_vote</code></td>
          <td>string?</td>
          <td
            >İstek sahibi giriş yapmışsa kendi oyu: <code>positive</code> ile <code>negative</code>
            ya da <code>neutral</code>.</td
          >
        </tr>
        <tr>
          <td><code>calorie_range_min</code></td>
          <td>integer?</td>
          <td>Resmi menü listesinde belirtilen alt kalori sınırı, kcal cinsinden.</td>
        </tr>
        <tr>
          <td><code>calorie_range_max</code></td>
          <td>integer?</td>
          <td>Resmi menü listesinde belirtilen üst kalori sınırı, kcal cinsinden.</td>
        </tr>
        <tr>
          <td><code>calculated_calories</code></td>
          <td>integer?</td>
          <td
            ><code>is_alternative = false</code> durumundaki ana yemeklerin efektif kalorilerinin toplamı.</td
          >
        </tr>
        <tr>
          <td><code>attribution</code></td>
          <td>string?</td>
          <td>Yasal kaynak gösterim metni.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h3>Yemek Detayları</h3>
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
          <td><code>order_index</code></td>
          <td>integer</td>
          <td>Yemeğin tabldottaki sıfırdan başlayan sıra numarası.</td>
        </tr>
        <tr>
          <td><code>name</code></td>
          <td>string</td>
          <td>Normalize edilmiş nihai yemek adı.</td>
        </tr>
        <tr>
          <td><code>raw_name</code></td>
          <td>string?</td>
          <td>Menüdeki ham isim nihai isimden farklıysa gösterilir, aynıysa serileştirilmez.</td>
        </tr>
        <tr>
          <td><code>is_alternative</code></td>
          <td>boolean</td>
          <td>Aynı sıra indeksindeki seçmeli/alternatif yemeklerde <code>true</code> döner.</td>
        </tr>
        <tr>
          <td><code>amount</code></td>
          <td>string?</td>
          <td>Porsiyon gramaj bilgisi, örneğin <code>200 gr</code> ya da <code>250 ml</code>.</td>
        </tr>
        <tr>
          <td><code>calories</code></td>
          <td>integer?</td>
          <td>Porsiyon başına kcal cinsinden kalori.</td>
        </tr>
        <tr>
          <td><code>price</code></td>
          <td>float?</td>
          <td>Dinamik hesaplanan TL cinsinden tavan birim fiyatı. Sezon dışında gizlenir.</td>
        </tr>
        <tr>
          <td><code>category</code></td>
          <td>string?</td>
          <td>Yemeğin ana katalog kategorisi.</td>
        </tr>
        <tr>
          <td><code>master_data.dish_id</code></td>
          <td>integer</td>
          <td>Eşleşen ana yemek kataloğu kimliği.</td>
        </tr>
        <tr>
          <td><code>master_data.is_celiac</code></td>
          <td>boolean</td>
          <td>Glutensiz / çölyak diyetine uygunluk durumu.</td>
        </tr>
        <tr>
          <td><code>master_data.is_vegan</code></td>
          <td>boolean</td>
          <td>Vegan diyetine uygunluk durumu.</td>
        </tr>
        <tr>
          <td><code>master_data.is_vegetarian</code></td>
          <td>boolean</td>
          <td>Vejetaryen diyetine uygunluk durumu.</td>
        </tr>
        <tr>
          <td><code>master_data.total_votes</code></td>
          <td>integer</td>
          <td>Yemeğe tüm zamanlarda verilen toplam oy sayısı.</td>
        </tr>
        <tr>
          <td><code>master_data.like_ratio</code></td>
          <td>float?</td>
          <td
            >0.0 ile 1.0 arasında beğeni oranı, yani <code>positive_votes / total_votes</code> formülü.</td
          >
        </tr>
        <tr>
          <td><code>master_data.dislike_ratio</code></td>
          <td>float?</td>
          <td
            >0.0 ile 1.0 arasında beğenmeme oranı, yani <code>negative_votes / total_votes</code> formülü.</td
          >
        </tr>
      </tbody>
    </table>
  </div>
</ContentPage>
