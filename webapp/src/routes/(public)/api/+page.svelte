<script>
  import ContentPage from '$lib/components/layout/ContentPage.svelte';
  import Seo from '$lib/components/ui/Seo.svelte';

  const apiSchema = {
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
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api#webpage',
        url: 'https://kepce.org/api',
        name: 'Genel Bakış | Kepçe',
        description:
          'Kepçe açık REST API servisinin mimarisi, kök adresi, HTTP önbellekleme katmanı, hata şeması ve kaynak listesi.',
        inLanguage: 'tr-TR'
      },
      {
        '@type': 'WebAPI',
        name: 'Kepçe Açık API',
        description:
          'KYK yurt yemekhane menüleri, fiyatlandırma ve topluluk verileri açık JSON REST API servisi',
        documentation: 'https://kepce.org/api',
        termsOfService: 'https://kepce.org/kullanim-kosullari',
        provider: {
          '@type': 'Organization',
          name: 'Kepçe',
          url: 'https://kepce.org/'
        }
      }
    ]
  };
</script>

<Seo
  title="Genel Bakış | Kepçe"
  description="Kepçe açık REST API servisinin mimarisi, kök adresi, HTTP önbellekleme katmanı, hata şeması ve kaynak listesi."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api"
  schema={apiSchema}
/>

<ContentPage title="Genel Bakış" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kepçe REST API, Türkiye genelindeki KYK yurtlarında çıkan günlük tabldot menülerini, tavan fiyat
    tarifelerini, yemek istatistiklerini ve topluluk etkileşimlerini standart JSON formatında sunar.
    Okuma odaklı temel menü, şehir, fiyatlandırma ve istatistik sorgulamaları için API anahtarı veya
    oturum açma zorunluluğu yoktur.
  </p>

  <h2>Kök Adres</h2>
  <p>
    Tüm istekler HTTPS üzerinden UTF-8 kodlamasıyla gerçekleştirilir. Servisin temel adresi
    şöyledir:
  </p>
  <pre data-lang="http"><code>https://kepce.org/api/v1</code></pre>
  <p>
    Sunucu zaman dilimi işlemleri Türkiye yerel saati olan Europe/Istanbul UTC+3 dilimine göre
    yürütülür. <code>today</code> anahtar kelimesini kullanan tüm uç noktalar Türkiye gününü baz alır.
  </p>

  <h2>Hızlı Başlangıç</h2>
  <p>
    Terminal üzerinden <code>curl</code> kullanarak İstanbul için bugünün onaylı menülerini sorgulamak
    için aşağıdaki komutu çalıştırabilirsiniz:
  </p>
  <pre data-lang="bash"><code
      >curl -s -H "User-Agent: BenimUygulamam/1.0 - iletisim@ornek.com" \
  "https://kepce.org/api/v1/menus?city=istanbul&amp;date=today"</code
    ></pre>

  <p>Örnek JSON çıktısı:</p>
  <pre data-lang="json" data-output="true"><code
      >[
  &#123;
    "id": 1420,
    "city_name": "İstanbul",
    "city_slug": "istanbul",
    "serve_date": "2026-11-11",
    "meal_type": "dinner",
    "source_type": "kykyemek",
    "status": "approved",
    "bot_commentary": "&#123;\"yorum\":\"Orman kebabı ve pirinç pilavı uyumu akşam sırasını uzatır.\"&#125;",
    "items": [
      &#123;
        "order_index": 0,
        "name": "Mercimek Çorbası",
        "is_alternative": false,
        "amount": "250 ml",
        "calories": 180,
        "price": 20.0,
        "category": "ÇORBALAR",
        "master_data": &#123;
          "dish_id": 12,
          "name": "Mercimek Çorbası",
          "is_celiac": false,
          "is_vegan": false,
          "is_vegetarian": true,
          "estimated_calories": 180,
          "total_votes": 142,
          "positive_votes": 128,
          "negative_votes": 14,
          "dislike_ratio": 0.0985,
          "like_ratio": 0.9014
        &#125;
      &#125;,
      &#123;
        "order_index": 1,
        "name": "Orman Kebabı",
        "is_alternative": false,
        "amount": "200 gr",
        "calories": 380,
        "price": 75.0,
        "category": "ANA YEMEKLER"
      &#125;
    ],
    "comment_count": 8,
    "rating_sum": 19,
    "vote_count": 23,
    "calorie_range_min": 800,
    "calorie_range_max": 950,
    "calculated_calories": 560,
    "attribution": "https://kepce.org - Veriler FSEK Ek Madde 8 ve TTK Madde 55 uyarınca kaynak belirtilerek kullanılabilir."
  &#125;
]</code
    ></pre>

  <h2>Önbellekleme</h2>
  <p>
    Okuma uç noktaları ağ trafiğini azaltmak ve yanıt sürelerini kısaltmak amacıyla SHA-256 tabanlı
    <code>ETag</code> üretir. Yanıt başlıklarında içeriğin güncellik süresine göre
    <code>Cache-Control</code> ve <code>Vary</code> bilgileri döner:
  </p>
  <ul>
    <li>
      Anonim sorgularda:
      <code
        >Cache-Control: public, max-age=&lt;ttl&gt;, s-maxage=7200, stale-while-revalidate=86400</code
      >
      ve <code>Vary: Accept-Encoding</code>
    </li>
    <li>
      Kullanıcıya özel oy bilgisini barındıran oturumlu sorgularda:
      <code>Cache-Control: private, no-cache, must-revalidate</code> ve
      <code>Vary: Cookie, Authorization, Accept-Encoding</code>
    </li>
    <li>
      Bulunamayan HTTP 404 yanıtlarında:
      <code>Cache-Control: public, max-age=300, s-maxage=600</code>
    </li>
  </ul>
  <p>
    İstemciler bir önceki yanıttan aldıkları <code>ETag</code> değerini sonraki isteklerde
    <code>If-None-Match</code> başlığıyla gönderebilir. Veri değişmemişse sunucu gövde göndermeden
    <code>304 Not Modified</code> döndürür. Sunucu <code>W/</code> zayıf etiket öneklerini ve
    <code>-gzip</code> soneklerini otomatik olarak normalize eder.
  </p>

  <h2>Hata Yanıtları</h2>
  <p>
    Servis üzerindeki tüm uç noktalar merkezi hata katmanını kullanır. Hata durumlarında yanıt
    gövdesi her zaman <code>error</code> anahtarını içeren bir JSON nesnesidir:
  </p>
  <pre data-lang="json" data-output="true"><code
      >&#123;
  "error": "Geçersiz tarih formatı. YYYY-MM-DD veya 'today' kullanılmalıdır."
&#125;</code
    ></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>HTTP Kodu</th>
          <th>Durum</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>200 OK</code></td>
          <td>Başarılı</td>
          <td>İstek başarıyla işlendi ve JSON verisi döndürüldü.</td>
        </tr>
        <tr>
          <td><code>204 No Content</code></td>
          <td>İçerik Yok</td>
          <td>İstek başarılı ancak döndürülecek yeni veri paketi bulunmuyor.</td>
        </tr>
        <tr>
          <td><code>304 Not Modified</code></td>
          <td>Değişmedi</td>
          <td><code>If-None-Match</code> başlığındaki ETag güncel veriyle eşleşiyor.</td>
        </tr>
        <tr>
          <td><code>308 Permanent Redirect</code></td>
          <td>Kalıcı Yönlendirme</td>
          <td
            >Eski <code>/api/v1/cities</code> yolları <code>/api/v1/public/cities</code> adresine yönlendirilir.</td
          >
        </tr>
        <tr>
          <td><code>400 Bad Request</code></td>
          <td>Hatalı İstek</td>
          <td>Eksik parametre, doğrulama hatası ya da geçersiz tarih ve JSON formatı.</td>
        </tr>
        <tr>
          <td><code>401 Unauthorized</code></td>
          <td>Yetkisiz</td>
          <td
            >Eksik/geçersiz JWT jetonu, süresi dolmuş oturum veya hatalı <code>X-API-Key</code>.</td
          >
        </tr>
        <tr>
          <td><code>403 Forbidden</code></td>
          <td>Yasaklı</td>
          <td>Kurtarma kodu onaylanmamış hesap, askıya alınmış kullanıcı veya yetkisiz rol.</td>
        </tr>
        <tr>
          <td><code>404 Not Found</code></td>
          <td>Bulunamadı</td>
          <td
            >İstenen menü, şehir, yorum veya kullanıcı kaydı bulunamadı. Yanıt 5 dakika
            önbelleklenir.</td
          >
        </tr>
        <tr>
          <td><code>409 Conflict</code></td>
          <td>Çakışma</td>
          <td>Aynı şehir, tarih ve öğün için mükerrer kayıt oluşturma girişimi.</td>
        </tr>
        <tr>
          <td><code>429 Too Many Requests</code></td>
          <td>Çok Fazla İstek</td>
          <td>Dakikalık hız sınırı veya günlük API anahtarı kotası aşıldı.</td>
        </tr>
        <tr>
          <td><code>500 Internal Server Error</code></td>
          <td>Sunucu Hatası</td>
          <td>Beklenmeyen veritabanı veya serileştirme hatası.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Serileştirme Kuralları</h2>
  <p>
    Veri transfer nesnelerinde değeri <code>null</code> olan isteğe bağlı alanlar ve boş diziler ağ
    yükünü azaltmak için JSON çıktısına dahil edilmez. Örneğin <code>takeaways</code> veya
    <code>alternatives</code>
    alanları boş olduğunda serileştirilmez. İstemci tarafında JSON ayrıştırıcıların eksik anahtarları
    varsayılan boş değer olarak ele alması gerekir.
  </p>

  <h2>İlgili Başlıklar</h2>
  <ul>
    <li>
      Otomatik veri çekimi ve hız limitleri kuralları için <a href="/api/bot-politikasi"
        >Kazma Kuralları</a
      > kılavuzunu inceleyebilirsiniz.
    </li>
    <li>
      Günlük tabldot listeleri ve geçmiş sorguları <a href="/api/menuler">Menüler</a> uç noktalarından
      yürütülür.
    </li>
    <li>
      Desteklenen iller ve il tespiti için <a href="/api/sehirler">Şehirler</a> listesini sorgulayabilirsiniz.
    </li>
    <li>
      Öğün tavan ücretleri ve kategori kuralları <a href="/api/fiyatlandirma">Fiyatlandırma</a> sayfasında
      detaylandırılmıştır.
    </li>
    <li>
      Menü değerlendirmeleri ve öğrenci oylamaları <a href="/api/yorumlar">Yorumlar</a> servisi üzerinden
      yönetilir.
    </li>
    <li>
      Oturum açma ve API anahtarı alma adımları <a href="/api/kimlik-dogrulama">Kimlik Doğrulama</a> bölümünde
      anlatılır.
    </li>
    <li>
      Yemek puanlama sıralamaları ve rozet verileri <a href="/api/profiller-ve-istatistikler"
        >İstatistikler</a
      > uç noktasından sağlanır.
    </li>
    <li>
      Topluluktan menü yükleme ve Web Push bildirimleri <a href="/api/veri-gonderimi-ve-sistem"
        >Veri Gönderimi</a
      > servisiyle gerçekleştirilir.
    </li>
  </ul>
</ContentPage>
