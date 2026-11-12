/**
 * Öbür Projeler - Veri Kütüğü
 * Kepçe ekosisteminde yer alan ve kardeş açık kaynak projeler.
 */

export const PROJECT_GROUPS = [
  {
    id: 'ekosistem',
    title: 'Başka başka projeler',
    desc: "Kepçe API'sini kullanan veya öğrenci hayatı ile ilgili tasarılar",
    projects: [
      {
        id: 'bigova',
        title: 'Bigova',
        desc: 'ÇOMÜ Biga öğrencileri için hazırlanan yerel web sitesi',
        author: {
          name: 'Bigova Ekibi',
          url: 'bigovapp@gmail.com'
        },
        link: {
          label: 'Siteyi Aç',
          url: 'https://bigova.vercel.app',
          isExternal: true
        }
      },
      {
        id: 'ogrencinerdeyer',
        title: 'Öğrenci Nerede Yer?',
        desc: 'Bütçeye göre mekan keşifleri, öğrenci puanları ve öğrencilerin ne ödediği ile ilgili mobil uygulama',
        author: {
          name: 'yagcioglutoprak',
          url: 'https://github.com/yagcioglutoprak'
        },
        link: {
          label: 'Siteyi Aç',
          url: 'https://ogrencinerdeyer.com',
          isExternal: true
        }
      }
    ]
  },
  {
    id: 'mutfak',
    title: 'Yan Projeler',
    desc: 'Kepçe geliştiricilerinin yaptığı diğer işler',
    projects: [
      {
        id: 'kepce-ara',
        title: 'Kepçe Ara',
        desc: 'SearXNG tabanlı arama motoru',
        author: {
          name: 'koder-cog',
          url: 'https://github.com/koder-cog'
        },
        link: {
          label: 'Siteyi Aç',
          url: '/ara',
          isExternal: false
        }
      },
      {
        id: 'turnike',
        title: 'Turnike',
        desc: 'GSBWIFI için GTK4 masaüstü istemcisi',
        author: {
          name: 'koder-cog',
          url: 'https://github.com/koder-cog/turnike'
        },
        link: {
          label: 'Projeyi Görüntüle',
          url: 'https://github.com/koder-cog/turnike',
          isExternal: true
        }
      }
    ]
  }
];
