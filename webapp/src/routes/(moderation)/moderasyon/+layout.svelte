<script>
  import '#styles/pages/_admin.css';
  import { page } from '$app/state';
  import { globalState } from '#lib/stores/appState.svelte.js';
  import Seo from '#lib/components/ui/Seo.svelte';
  import SidebarIsland from '#lib/components/layout/SidebarIsland.svelte';
  import Loader from '#lib/components/ui/Loader.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';

  let { children } = $props();

  const navConfig = [
    {
      id: 'mutfak',
      title: 'Mutfak',
      links: [
        { href: '/moderasyon/mutfak/yemekler', label: 'Yemekler' },
        { href: '/moderasyon/mutfak/tabela', label: 'Tabela' },
        { href: '/moderasyon/mutfak/kapsama', label: 'Kapsama matrisi' },
        { href: '/moderasyon/mutfak/gonderimler', label: 'Gönderimler' },
        { href: '/moderasyon/mutfak/bot', label: 'Kepçe Bot' }
      ]
    },
    {
      id: 'yorumlar',
      title: 'Yorumlar',
      links: [{ href: '/moderasyon/yorumlar', label: 'Tüm yorumlar' }]
    },
    {
      id: 'denetim',
      title: 'Denetim',
      links: [
        {
          href: '/moderasyon/denetim/sikayetler?tip=icerik',
          label: 'İçerik şikayetleri',
          isActive: (path, url) => {
            const tip = url?.searchParams.get('tip');
            return path.includes('/denetim/sikayetler') && (!tip || tip === 'icerik');
          }
        },
        {
          href: '/moderasyon/denetim/sikayetler?tip=hata',
          label: 'Hata bildirimleri',
          isActive: (path, url) =>
            path.includes('/denetim/sikayetler') && url?.searchParams.get('tip') === 'hata'
        },
        {
          href: '/moderasyon/denetim/sikayetler?tip=iletisim',
          label: 'İletişim mesajları',
          isActive: (path, url) =>
            path.includes('/denetim/sikayetler') && url?.searchParams.get('tip') === 'iletisim'
        },
        { href: '/moderasyon/denetim/kullanicilar', label: 'Kullanıcılar' }
      ]
    },
    {
      id: 'altyapi',
      title: 'Altyapı',
      links: [
        { href: '/moderasyon/altyapi/sistem-sagligi', label: 'Sistem sağlığı' },
        { href: '/moderasyon/altyapi/veritabani', label: 'Veritabanı konsolu' },
        { href: '/moderasyon/altyapi/olaylar', label: 'Olaylar' },
        { href: '/moderasyon/altyapi/etiketler', label: 'Etiketler' }
      ]
    }
  ];

  let currentPath = $derived(page.url.pathname);
  let isCollapsed = $state(false);
</script>

<Seo title="Yönetim Paneli | Kepçe" noindex={true} />

<h1 class="sr-only">Yönetim Paneli</h1>

{#if !globalState.isReady}
  <div class="stats-placeholder">
    <Loader size={48} />
  </div>
{:else if globalState.isModerator}
  <div class="sidebar-layout" class:sidebar-layout--collapsed={isCollapsed}>
    <SidebarIsland
      {navConfig}
      title="Yönetim Paneli"
      {currentPath}
      placeholder="Yönetim Sayfası Seçiniz"
      bind:isCollapsed
    />

    <section class="sidebar-content">
      {@render children()}
    </section>
  </div>
{:else}
  <EmptyState
    statusCode={403}
    title="Erişim Yetkiniz Yok"
    desc="Bu alanı görüntülemek için moderatör yetkisi gereklidir."
  />
{/if}
