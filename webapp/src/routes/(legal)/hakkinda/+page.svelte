<script>
  import ContentPage from '#lib/components/layout/ContentPage.svelte';
  import Seo from '#lib/components/ui/Seo.svelte';

  const aboutSchema = {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'BreadcrumbList',
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: 'Ana Sayfa', item: 'https://kepce.org/' },
          { '@type': 'ListItem', position: 2, name: 'Hakkında', item: 'https://kepce.org/hakkinda' }
        ]
      },
      {
        '@type': 'AboutPage',
        '@id': 'https://kepce.org/hakkinda#webpage',
        url: 'https://kepce.org/hakkinda',
        name: 'Hakkında | Kepçe',
        description:
          'Kepçe, KYK yurtlarında çıkan günlük yemek menülerini reklamsız ve tek yerde gösteren, kaynak kodu AGPL v3 ile yayımlanan bir sitedir.',
        inLanguage: 'tr-TR'
      },
      {
        '@type': 'Organization',
        '@id': 'https://kepce.org/#organization',
        name: 'Kepçe',
        url: 'https://kepce.org/',
        logo: 'https://kepce.org/icon-512.png'
      }
    ]
  };
</script>

<Seo
  title="Hakkında | Kepçe"
  description="Kepçe, KYK yurtlarında çıkan günlük yemek menülerini reklamsız ve tek yerde gösteren, kaynak kodu AGPL v3 ile yayımlanan bir sitedir."
  image="https://kepce.org/api/v1/public/og/page/hakkinda"
  schema={aboutSchema}
/>

<ContentPage title="Hakkında" dateLabel="Yayımlanma tarihi: 5 Ağustos 2026">
  <p>
    Kepçe, KYK yurtlarında çıkan günlük yemek menülerini reklamsız ve tek yerde gösteren bir
    sitedir. Geliştiriciler için JSON API de sunar, kaynak kodu AGPL v3 lisansıyla GitHub'da durur.
  </p>

  <h2>Bu site kimin?</h2>
  <p>
    Benim... Peki kimim ben? Güncel olarak bir KYK yurdunda kalan ve KYK tabldotlarından beslenen
    sıradan bir üniversite öğrencisiyim. Yani doğrudan sizin gibi biriyim ve bu sitenin asıl
    kullanıcısıyım.
  </p>
  <p>
    Siteyle ilgili bir konuda bana yazmak isterseniz <a href="/iletisim">iletişim</a> sayfasından ulaşabilirsiniz.
  </p>

  <h2>Güvenilir mi?</h2>
  <p>
    Evet. Şifreler ve oturumlar modern güvenlik pratikleriyle korunuyor, gereksiz kişisel veri
    toplanmıyor. Kaynak kodu AGPL v3 ile açık olduğu için arkada ne döndüğünü kendiniz de
    görebilirsiniz.
  </p>

  <h2>Bana ne faydası var?</h2>
  <p>Sizin kim olduğunuza göre değişir:</p>
  <ul>
    <li>
      Düz kullanıcıysanız yurdunuzun menüsüne reklamlara boğulmadan, saniyeler içinde bakıp
      çıkabilirsiniz.
    </li>
    <li>
      Geliştiriciyseniz ve kendi arayüzünüzü ya da botunuzu yapmak istiyorsanız API üzerinden
      menüleri doğrudan çekebilirsiniz.
    </li>
  </ul>

  <h2>Masraflar kimin cebinden çıkıyor? Gelir modeliniz nedir?</h2>
  <p>
    Alan adı ve sunucu masraflarını şimdilik kendim ödüyorum. Sitede reklam yok, gelir beklentisiyle
    çalışmıyor.
  </p>

  <h2>Projeye nasıl katkı sağlayabilirim?</h2>
  <ul>
    <li>
      Geliştiriciyseniz <a
        href="https://github.com/koder-cog/kepce"
        target="_blank"
        rel="noopener noreferrer">GitHub</a
      > deposunda kodları inceleyebilir, hata düzeltebilir veya yeni özellik için PR gönderebilirsiniz.
    </li>
    <li>
      Kullanıcıysanız sitede gördüğünüz hataları bildirebilir veya diğer öğrencilere
      önerebilirsiniz. En büyük katkı uygulamanın kullanılmasıdır.
    </li>
  </ul>

  <p>
    Menülere yorum yazmak isterseniz <a href="/kayit">kayıt olabilir</a> veya hesabınız varsa
    doğrudan <a href="/giris">giriş yapabilirsiniz</a>.
  </p>
</ContentPage>
