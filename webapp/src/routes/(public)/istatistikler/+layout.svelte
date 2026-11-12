<script>
  import '@/styles/pages/_statistics.css';
  import { page } from '$app/stores';
  import SidebarIsland from '$lib/components/layout/SidebarIsland.svelte';

  let { children } = $props();

  const navConfig = [
    {
      id: 'yemekler',
      title: 'Yemekler',
      links: [{ href: '/istatistikler/yemekler', label: 'Yemek analizleri' }]
    },
    {
      id: 'topluluk',
      title: 'Topluluk',
      links: [
        { href: '/istatistikler/yorumlar', label: 'En beğenilen yorumlar' },
        { href: '/istatistikler/insaniyet', label: 'İnsaniyet tablosu' }
      ]
    },
    {
      id: 'sistem',
      title: 'Sistem',
      links: [{ href: '/istatistikler/denetim', label: 'Denetim hareketleri' }]
    }
  ];

  let currentPath = $derived($page.url.pathname);
  let isCollapsed = $state(false);
</script>

<div class="sidebar-layout" class:sidebar-layout--collapsed={isCollapsed}>
  <SidebarIsland
    {navConfig}
    title="İstatistikler"
    {currentPath}
    placeholder="İstatistik Sayfası Seçiniz"
    bind:isCollapsed
  />

  <section class="sidebar-content">
    {@render children()}
  </section>
</div>
