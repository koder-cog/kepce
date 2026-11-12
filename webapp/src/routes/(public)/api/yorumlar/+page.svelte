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
            name: 'Yorumlar',
            item: 'https://kepce.org/api/yorumlar'
          }
        ]
      },
      {
        '@type': 'WebPage',
        '@id': 'https://kepce.org/api/yorumlar#webpage',
        url: 'https://kepce.org/api/yorumlar',
        name: 'Yorumlar | Kepçe API',
        description: 'Menü yorumları, tabldot yemek oyları, reaksiyonlar ve yorum veri modeli.',
        inLanguage: 'tr-TR'
      }
    ]
  };
</script>

<Seo
  title="Yorumlar | Kepçe API"
  description="Menü yorumları, tabldot yemek oyları, reaksiyonlar ve yorum veri modeli."
  image="https://kepce.org/api/v1/public/og/page/rehber"
  canonical="https://kepce.org/api/yorumlar"
  {schema}
/>

<ContentPage title="Yorumlar" dateLabel="Son güncelleme: 11 Kasım 2026">
  <p>
    Kepçe topluluk katmanında menü yorumları ve yemek oyları tek bir yapı altında toplanır. Yorum
    okuma uç noktaları herkese açıktır. Yorum yazma, düzenleme ve reaksiyon işlemleri kullanıcı
    oturumu gerektirir.
  </p>

  <h2>Yorum ve Yemek Oylaması</h2>
  <p>
    Yorum oluşturma uç noktası hem serbest metinli tartışmaları hem de yemek bazlı tabldot
    puanlamalarını tek şemada işler:
  </p>
  <ul>
    <li>
      Metin alanı olan <code>comment</code> boş bırakılan kayıtlar salt oy sayılır. Bu kayıtlarda
      <code>sentiment</code> alanı <code>neutral</code> olamaz, <code>positive</code> ya da
      <code>negative</code> zorunludur.
    </li>
    <li>
      <code>is_tabldot: false</code> olan ve metin içeren serbest yorumlarda <code>sentiment</code>
      alanı her zaman <code>neutral</code> olmalıdır.
    </li>
    <li>
      <code>is_tabldot: true</code> olan ve <code>dish_id</code> içeren tabldot değerlendirmelerinde
      verilen <code>positive</code> veya <code>negative</code> oylar doğrudan yemek oylamasına işlenir
      ve yemeğin sıralama puanını etkiler.
    </li>
    <li>
      <code>dish_id</code> gönderildiğinde ilgili yemeğin gerçekten o günkü menüde yer alıp almadığı sunucu
      tarafından doğrulanır.
    </li>
  </ul>

  <h2>Uç Noktalar</h2>

  <h3>1. Menü Yorum Ağacı</h3>
  <p>
    Belirtilen menüye ait tüm yorumları kronolojik kök sırasıyla ve <code>children</code>
    alt yanıtlarıyla birlikte ağaç formatında döndürür. İstek sahibi giriş yapmışsa engellediği ve kendisini
    engelleyen kullanıcıların yorumları otomatik olarak maskelenir.
  </p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/comments/menu/&#123;menu_id&#125;</code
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
          <td><code>menu_id</code></td>
          <td>Path</td>
          <td>integer</td>
          <td>Menü tekil kimlik numarası.</td>
        </tr>
        <tr>
          <td><code>limit</code></td>
          <td>Query</td>
          <td>integer</td>
          <td>Sayfa başına kök yorum sayısı, varsayılan 100 ve en fazla 500.</td>
        </tr>
        <tr>
          <td><code>offset</code></td>
          <td>Query</td>
          <td>integer</td>
          <td>Atlanacak kök yorum sayısı, varsayılan 0.</td>
        </tr>
      </tbody>
    </table>
  </div>

  <h3>2. Son Yorumlar Akışı</h3>
  <p>Platform genelinde en son yazılan yorumları düz liste olarak döndürür.</p>
  <pre data-lang="http"><code>GET https://kepce.org/api/v1/comments/recent?limit=10</code></pre>
  <p><code>limit</code> parametresi varsayılan olarak 10, en fazla 50 değerini alır.</p>

  <h3>3. Yorum Gönder</h3>
  <p>
    Kurtarma anahtarını doğrulamış ve <code>is_verified = true</code> durumundaki kullanıcı oturumu
    gerektirir. Yanıt zinciri derinliği en fazla <strong>10 seviye</strong> olabilir. Gönderilen metin
    sunucu tarafından TCKN, telefon numarası, HTML/XSS etiketleri ve spam örüntülerine karşı denetlenir.
  </p>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/comments</code></pre>

  <div class="table-wrapper">
    <table class="table">
      <thead>
        <tr>
          <th>Alan</th>
          <th>Tip</th>
          <th>Zorunlu</th>
          <th>Açıklama</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><code>menu_id</code></td>
          <td>integer</td>
          <td>Evet</td>
          <td>Yorumun yapılacağı menü ID değeri.</td>
        </tr>
        <tr>
          <td><code>dish_id</code></td>
          <td>integer?</td>
          <td>Hayır</td>
          <td>Yorum belirli bir yemeğe yapılıyorsa ana yemek kimliği.</td>
        </tr>
        <tr>
          <td><code>comment</code></td>
          <td>string?</td>
          <td>Hayır</td>
          <td>En fazla 280 karakterden oluşan yorum metni.</td>
        </tr>
        <tr>
          <td><code>sentiment</code></td>
          <td>string</td>
          <td>Evet</td>
          <td><code>positive</code>, <code>negative</code> ya da <code>neutral</code>.</td>
        </tr>
        <tr>
          <td><code>parent_id</code></td>
          <td>UUID?</td>
          <td>Hayır</td>
          <td>Başka bir yoruma yanıt veriliyorsa üst yorumun UUID değeri.</td>
        </tr>
        <tr>
          <td><code>is_tabldot</code></td>
          <td>boolean?</td>
          <td>Hayır</td>
          <td
            >Yemek değerlendirmesi için <code>true</code>, serbest yorum için
            <code>false</code>.</td
          >
        </tr>
      </tbody>
    </table>
  </div>

  <p>Örnek istek gövdesi:</p>
  <pre data-lang="json"><code
      >&#123;
  "menu_id": 1420,
  "dish_id": 12,
  "comment": "Mercimek çorbası bugün tam kıvamındaydı, sıcak geldi.",
  "sentiment": "positive",
  "is_tabldot": true
&#125;</code
    ></pre>

  <h3>4. Yorum Düzenle</h3>
  <p>
    Kullanıcı yalnızca kendi yazdığı ve silinmemiş bir yorumu güncelleyebilir. Yorum oluşturulduktan
    sonraki ilk <strong>180 saniye</strong> içinde yapılan düzenlemeler sessiz düzeltme sayılır ve
    <code>is_edited</code>
    bayrağını <code>true</code> yapmaz. 180 saniye sonrasında yapılan güncellemelerde
    <code>updated_at</code>
    damgalanır ve yanıtta
    <code>is_edited: true</code> döner.
  </p>
  <pre data-lang="http"><code>PUT https://kepce.org/api/v1/comments/&#123;hash&#125;</code></pre>
  <pre data-lang="json"><code
      >&#123;
  "comment": "Mercimek çorbası bugün tam kıvamındaydı, limonla harika oldu."
&#125;</code
    ></pre>

  <h3>5. Yorum Sil</h3>
  <p>
    Yorum sahibi veya yöneticiler tarafından çağrılabilir. <code>children</code> alt yanıtlarının
    yetim kalmaması ve tartışma ağacının bozulmaması için kayıt satırı korunur. Ancak
    <code>user_id</code> bağı koparılarak <code>null</code> yapılır, <code>is_deleted: true</code>
    olarak işaretlenir ve veritabanındaki metin fiziksel olarak <code>[Bu içerik silinmiş]</code>
    ifadesiyle ezilir.
  </p>
  <pre data-lang="http"><code>DELETE https://kepce.org/api/v1/comments/&#123;hash&#125;</code></pre>

  <h3>6. Yorum Reaksiyonu</h3>
  <p>
    Doğrulanmış kullanıcıların bir yoruma olumlu ya da olumsuz tepki vermesini sağlar. Reaksiyon
    türü <code>up</code> veya <code>down</code> olabilir. Aynı reaksiyon tekrar gönderilirse oy geri
    çekilir. Karşıt reaksiyon gönderildiğinde ise oy yönü değiştirilir. Başka bir kullanıcının
    yorumuna verilen her <code>up</code>
    reaksiyonu yazarın karmasını 1 artırır.
  </p>
  <pre data-lang="http"><code>POST https://kepce.org/api/v1/comments/react</code></pre>
  <pre data-lang="json"><code
      >&#123;
  "vote_id": "550e8400-e29b-41d4-a716-446655440000",
  "type": "up"
&#125;</code
    ></pre>

  <h2>Yorum Veri Modeli</h2>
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
          <td>UUID</td>
          <td>Yorumun tekil kimliği.</td>
        </tr>
        <tr>
          <td><code>menu_id</code></td>
          <td>integer</td>
          <td>Bağlı olduğu menü ID değeri.</td>
        </tr>
        <tr>
          <td><code>parent_id</code></td>
          <td>UUID?</td>
          <td>Üst yorum kimliği. Kök yorumlarda <code>null</code> döner.</td>
        </tr>
        <tr>
          <td><code>parent_username</code></td>
          <td>string?</td>
          <td>Yanıt verilen üst yorum yazarının rumuzu.</td>
        </tr>
        <tr>
          <td><code>dish_name</code></td>
          <td>string?</td>
          <td>Yorum bir yemeğe bağlıysa yemeğin adı.</td>
        </tr>
        <tr>
          <td><code>comment</code></td>
          <td>string?</td>
          <td
            >Yorum metni. Silinmişse <code>[bu yorum silinmiş]</code>, engellenmişse maskeli metin
            döner.</td
          >
        </tr>
        <tr>
          <td><code>sentiment</code></td>
          <td>string</td>
          <td><code>positive</code>, <code>negative</code> ya da <code>neutral</code>.</td>
        </tr>
        <tr>
          <td><code>is_tabldot</code></td>
          <td>boolean</td>
          <td>Tabldot değerlendirmesi olup olmadığı.</td>
        </tr>
        <tr>
          <td><code>user</code></td>
          <td>object</td>
          <td
            >Yazar bilgisi: <code>id</code> ile <code>nickname</code> ve <code>avatar_url</code>.
            Silinmişse kimlik sıfır (nil) UUID döner.</td
          >
        </tr>
        <tr>
          <td><code>reaction_summary</code></td>
          <td>object</td>
          <td
            >Reaksiyon özeti: <code>up</code> ve <code>down</code> sayıları ile kullanıcının kendi
            oyu. Kendi oyu <code>up</code> ile <code>down</code> ya da <code>null</code> döner.</td
          >
        </tr>
        <tr>
          <td><code>children</code></td>
          <td>array</td>
          <td>Bu yoruma gelen alt yanıtlar listesi.</td>
        </tr>
        <tr>
          <td><code>created_at</code></td>
          <td>string, ISO 8601</td>
          <td>UTC formatında oluşturulma zamanı.</td>
        </tr>
        <tr>
          <td><code>is_deleted</code></td>
          <td>boolean</td>
          <td>Silinmiş yorumlarda <code>true</code>.</td>
        </tr>
        <tr>
          <td><code>deletion_type</code></td>
          <td>string?</td>
          <td>Silinme türü: <code>user</code> veya <code>admin</code>.</td>
        </tr>
        <tr>
          <td><code>is_blocked</code></td>
          <td>boolean</td>
          <td>Yazar ile okuyucu arasında engelleme ilişkisi varsa <code>true</code>.</td>
        </tr>
        <tr>
          <td><code>is_edited</code></td>
          <td>boolean</td>
          <td>İlk 180 saniyeden sonra düzenlenmişse <code>true</code>.</td>
        </tr>
      </tbody>
    </table>
  </div>
</ContentPage>
