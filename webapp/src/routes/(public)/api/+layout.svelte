<script>
  import { page } from '$app/stores';
  import SidebarIsland from '$lib/components/layout/SidebarIsland.svelte';

  let { children } = $props();

  const navConfig = [
    {
      id: 'baslangic',
      title: 'Başlangıç',
      links: [
        { href: '/api', label: 'Genel bakış' },
        { href: '/api/bot-politikasi', label: 'Kazma kuralları' }
      ]
    },
    {
      id: 'acik-kaynaklar',
      title: 'Veri Türleri',
      links: [
        { href: '/api/menuler', label: 'Menüler' },
        { href: '/api/sehirler', label: 'Şehirler' },
        { href: '/api/fiyatlandirma', label: 'Fiyatlandırma' }
      ]
    },
    {
      id: 'topluluk',
      title: 'Topluluk',
      links: [
        { href: '/api/yorumlar', label: 'Yorumlar' },
        { href: '/api/kimlik-dogrulama', label: 'Kimlik doğrulama' },
        { href: '/api/profiller-ve-istatistikler', label: 'İstatistikler' },
        { href: '/api/veri-gonderimi-ve-sistem', label: 'Veri gönderimi' }
      ]
    }
  ];

  let currentPath = $derived($page.url.pathname);
  let isCollapsed = $state(false);
</script>

<div class="sidebar-layout" class:sidebar-layout--collapsed={isCollapsed}>
  <SidebarIsland {navConfig} {currentPath} placeholder="API Sayfası Seçiniz" bind:isCollapsed />

  <section class="sidebar-content">
    {@render children()}
  </section>
</div>
