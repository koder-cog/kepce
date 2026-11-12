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
            name: 'İstatistikler',
            item: 'https://kepce.org/api/profiller-ve-istatistikler'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/profiller-ve-istatistikler#webpage',
        url: 'https://kepce.org/api/profiller-ve-istatistikler',
        name: 'İstatistikler | Kepçe API',
        description:
          'Kullanıcı profilleri, seviye ve karma hesaplamaları, rozet kuralları ve yemek liderlik sıralamaları.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="İstatistikler | Kepçe API"
  description="Kullanıcı profilleri, seviye ve karma hesaplamaları, rozet kuralları ve yemek liderlik sıralamaları."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/profiller-ve-istatistikler"
  {schema}
/>

<ContentPage title="İstatistikler" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kullanıcıların genel profilleri, kazandıkları rozetler, seviye ilerlemeleri ve Türkiye
    genelindeki yemek beğeni sıralamaları bu uç noktalardan sorgulanır.
  </p>

  <h2>Profil Uç Noktaları</h2>

  <h3>1. Profil Detayı</h3>
  <p>
    Rumuz üzerinden büyük-küçük harf duyarsız olarak kullanıcının herkese açık profilini,
    rozetlerini ve seviye ilerlemesini döner. İstek sahibi giriş yapmışsa yanıtta <code
      >is_blocked</code
    >
    ve
    <code>is_blocked_by</code> alanları da yer alır.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/profile/&#123;username&#125;</code></pre>

  <h3>2. Kullanıcı Yorumları</h3>
  <ul>
    <li>
      <code>GET /api/v1/profile/&#123;username&#125;/comments?page=1&amp;limit=20</code>:
      Kullanıcının yazdığı yorumları sayfalanmış liste olarak döner.
    </li>
    <li>
      <code>GET /api/v1/profile/&#123;username&#125;/stats/dashboard</code>: Kullanıcının
      <code>favorite_meals</code> favori yemeklerini, <code>pinned_meals</code> sabitlediği yemeklerini,
      beğendiği son 10 yorumu ve en çok beğendiği 5 yazarı döner.
    </li>
    <li>
      <code>PUT /api/v1/profile/me/pinned-badges</code>: Kullanıcının kazandığı rozetler arasından
      en fazla 5 tanesini profilinde sergilemek üzere sabitler.
    </li>
    <li>
      <code>POST /api/v1/profile/block/&#123;blocked_id&#125;</code> ve
      <code>DELETE /api/v1/profile/block/&#123;blocked_id&#125;</code>: Belirtilen UUID'ye sahip
      kullanıcıyı engeller veya engeli kaldırır.
    </li>
  </ul>

  <h2>Seviye Formülü</h2>
  <p>Kullanıcı seviyesi, negatif olmayan karma puanı üzerinden karekök eğrisiyle hesaplanır:</p>
  <pre data-lang="text"><code>level = 1 + floor(sqrt(max(karma, 0) / 10.0))</code></pre>
  <p>
    Profil sorgularında aşağıdaki koşulları sağlayan kullanıcılara rozetleri ve rozetin
    <code>karma_reward</code> puanı otomatik olarak tanımlanır:
  </p>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Rozet Kodu</th>
          <th>Kazanım Koşulu</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>ilk_kepce</code></td>
          <td>En az 1 silinmemiş yorum yazmak.</td>
        </tr>
        <tr>
          <td><code>demir_mide</code></td>
          <td>Kayıt üzerinden 7 gün geçmesi ve en az 1 yorum veya 1 upvote yapmış olmak.</td>
        </tr>
        <tr>
          <td><code>kurumsal_caresizlik</code></td>
          <td>Kayıt üzerinden 30 gün geçmesi.</td>
        </tr>
        <tr>
          <td><code>stokholm_sendromu</code></td>
          <td>Kayıt üzerinden 100 gün geçmesi.</td>
        </tr>
        <tr>
          <td><code>demirbas</code></td>
          <td>Kayıt üzerinden 180 gün geçmesi.</td>
        </tr>
        <tr>
          <td><code>hucre_hapsi</code></td>
          <td>Kayıt üzerinden 365 gün geçmesi.</td>
        </tr>
        <tr>
          <td><code>vefakar</code></td>
          <td>Diğer yorumlara toplam en az 30 upvote vermek.</td>
        </tr>
        <tr>
          <td><code>klavyesor</code></td>
          <td>En az 100 silinmemiş yorum yazmak.</td>
        </tr>
        <tr>
          <td><code>halkin_adami</code></td>
          <td>Tek bir yorumda en az 50 upvote almak.</td>
        </tr>
        <tr>
          <td><code>kanaat_onderi</code></td>
          <td>Yorumlarına toplamda en az 500 upvote almak.</td>
        </tr>
        <tr>
          <td><code>muzmin_muhalif</code> (Gizli)</td>
          <td>Diğer yorumlara toplam en az 50 downvote vermek.</td>
        </tr>
        <tr>
          <td><code>linc_kurbani</code> (Gizli)</td>
          <td>Tek bir yorumda en az 50 downvote almak.</td>
        </tr>
        <tr>
          <td><code>caylak_gammaz</code></td>
          <td>En az 1 içerik raporu göndermek.</td>
        </tr>
        <tr>
          <td><code>fahri_mufettis</code></td>
          <td
            >En az 10 onaylanmış içerik raporu göndermek. Durum <code>resolved</code> olmalıdır.</td
          >
        </tr>
        <tr>
          <td><code>kacak_asci</code></td>
          <td>En az 1 onaylanmış menü gönderimi yapmak. Her onay 25 puan karma kazandırır.</td>
        </tr>
        <tr>
          <td><code>derin_devlet</code> / <code>bas_muhbir</code> / <code>bakanlik_ajani</code></td>
          <td>Sırasıyla 5, 10 ve 50 onaylanmış menü gönderimi yapmak.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h2>Platform İstatistikleri Uç Noktaları</h2>

  <h3>1. Yemek Sıralamaları</h3>
  <p>
    Kullanıcıların verdiği yemek oylarından hesaplanan net skora göre en beğenilen veya en az
    beğenilen yemekleri sıralar. Pozitif oylar artı bir, negatif oylar eksi bir puan değerindedir.
  </p>
  <pre data-lang="http"><code
      >GET https://kepce.org/api/v1/statistics/top-dishes
GET https://kepce.org/api/v1/statistics/worst-dishes</code
    ></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Parametre</th>
          <th>Tip</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>limit</code></td>
          <td>integer</td>
          <td>Döndürülecek yemek sayısı, varsayılan 10 ve en fazla 100.</td>
        </tr>
        <tr>
          <td><code>city_slug</code></td>
          <td>string?</td>
          <td>Belirli bir şehre göre filtreleme, örneğin <code>ankara</code>.</td>
        </tr>
        <tr>
          <td><code>timeframe</code></td>
          <td>string?</td>
          <td
            >Zaman aralığı: 1 günlük <code>daily</code>, 7 günlük <code>weekly</code>, 30 günlük
            <code>monthly</code>
            ya da 365 günlük <code>yearly</code>.</td
          >
        </tr>
      </tbody>
    </table>
  </div>

  <p>Örnek JSON çıktısı:</p>
  <pre data-lang="json" data-output="true"><code
      >[
  &#123;
    "dish_id": 48,
    "name": "Tavuk Şinitzel",
    "score": 312,
    "total_votes": 350,
    "average_rating": 0.9457
  &#125;
]</code
    ></pre>

  <h3>2. Popüler Yorumlar</h3>
  <ul>
    <li>
      <code>GET /api/v1/statistics/comments/top?limit=10&amp;timeframe=monthly</code>: Net reaksiyon
      puanına göre en yüksek puanlı yorumları döndürür. Sıralama <code>up - down</code> formülüyle yapılır.
    </li>
    <li>
      <code>GET /api/v1/statistics/trending-tags?limit=10</code>: Son 30 günde yemeklere en çok
      atanan etiketleri döndürür. Yanıtta <code>name</code>, <code>count</code> ile
      <code>category</code> alanları yer alır.
    </li>
    <li>
      <code>GET /api/v1/statistics/dish/&#123;dish_id&#125;/tags</code>: Belirli bir yemeğe atanmış
      etiketleri listeler.
    </li>
  </ul>

  <h3>3. Şeffaflık İstatistikleri</h3>
  <ul>
    <li>
      <code>GET /api/v1/statistics/moderation?timeframe=monthly</code>: Toplam rapor sayısı,
      çözümlenen raporlar, çözüm oranı, silinen yorum sayısı, kategori dağılımı ve son moderasyon
      işlemlerini döndürür.
    </li>
    <li>
      <code>GET /api/v1/statistics/humanity</code>: Rapor çözüm istatistiklerini ve en çok onaylı
      rapor gönderen ilk 5 katkıcıyı döndürür. <code>opt_out_statistics</code> tercihi
      <code>true</code> olan kullanıcılar Anonim olarak maskelenir.
    </li>
  </ul>
</ContentPage>
