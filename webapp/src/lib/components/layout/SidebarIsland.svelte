<script>
  import { onMount, onDestroy } from 'svelte';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { icon } from '#lib/components/ui/icons.js';
  import { slide } from 'svelte/transition';
  import { backOut, sineIn } from 'svelte/easing';
  import Dropdown from '#lib/components/ui/Dropdown.svelte';

  let {
    navConfig = [],
    title = 'Menü',
    currentPath = '',
    placeholder = 'Sayfa Seçiniz',
    isCollapsed = $bindable(false)
  } = $props();

  let navState = $state({});
  let isInteractive = $state(false);

  $effect.pre(() => {
    for (const g of navConfig) {
      if (navState[g.id] === undefined) {
        navState[g.id] = true;
      }
    }
  });

  function toggleGroup(id) {
    navState[id] = !navState[id];
  }

  let dropdownGroups = $derived.by(() => {
    const currentUrl = page.url;
    return navConfig.map((group) => ({
      ...group,
      links: (group.links || []).map((link) =>
        typeof link.isActive === 'function'
          ? { ...link, isActive: (path) => link.isActive(path, currentUrl) }
          : link
      )
    }));
  });

  function isActive(link) {
    if (link.isActive && typeof link.isActive === 'function') {
      return link.isActive(currentPath, page.url);
    }
    const cleanHref = (link.href || '').split('?')[0];
    if (cleanHref === '/api') {
      return currentPath === '/api';
    }
    return currentPath === cleanHref || currentPath.startsWith(cleanHref + '/');
  }

  function toggleSidebar() {
    isCollapsed = !isCollapsed;
    if (typeof localStorage !== 'undefined') {
      try {
        localStorage.setItem('kepce_sidebar_collapsed', String(isCollapsed));
      } catch (err) {
        // depolama kotası veya erişim kısıtı
      }
    }
  }

  function handleKeyDown(e) {
    const active = document.activeElement;
    if (
      active &&
      (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA' || active.isContentEditable)
    ) {
      return;
    }

    if (e.key === '[' || (e.altKey && e.key.toLowerCase() === 's')) {
      e.preventDefault();
      toggleSidebar();
    }
  }

  onMount(() => {
    window.addEventListener('keydown', handleKeyDown);
    if (typeof requestAnimationFrame !== 'undefined') {
      requestAnimationFrame(() => {
        isInteractive = true;
      });
    } else {
      isInteractive = true;
    }
  });

  onDestroy(() => {
    if (typeof window !== 'undefined') {
      window.removeEventListener('keydown', handleKeyDown);
    }
  });
</script>

<!-- Mobil Seçim Açılır Menüsü -->
<div class="sidebar-mobile-nav">
  <Dropdown
    groups={dropdownGroups}
    value={currentPath}
    onChange={(url) => goto(url)}
    {placeholder}
  />
</div>

<!-- Masaüstü Morphing Ada Menüsü -->
<aside
  class="sidebar-island"
  class:sidebar-island--collapsed={isCollapsed}
  class:is-interactive={isInteractive}
  aria-label={title}
>
  <div class="sidebar-island__top">
    <button
      type="button"
      class="sidebar-island__toggle-btn"
      onclick={toggleSidebar}
      aria-expanded={!isCollapsed}
      aria-label={isCollapsed ? 'Yan menüyü genişlet' : 'Yan menüyü daralt'}
      title={isCollapsed ? 'Yan menüyü genişlet' : 'Yan menüyü daralt'}
    >
      <span class="sidebar-island__toggle-icon" class:is-collapsed={isCollapsed}>
        {@html icon(isCollapsed ? 'expand' : 'shrink', 16)}
      </span>
    </button>
  </div>

  <div class="sidebar-island__nav-wrapper">
    <div class="sidebar-island__nav-inner">
      <nav class="sidebar__nav" aria-hidden={isCollapsed}>
        {#each navConfig as group}
          <div class="sidebar-nav-group">
            <button
              class="sidebar-nav-group__title"
              class:open={navState[group.id]}
              onclick={() => toggleGroup(group.id)}
              tabindex={isCollapsed ? -1 : 0}
            >
              {group.title}
              <div class="sidebar-nav-group__chevron">{@html icon('chevronDown')}</div>
            </button>
            {#if navState[group.id]}
              <div
                class="sidebar-nav-group__links"
                transition:slide={{ duration: isInteractive ? 280 : 0, easing: backOut }}
              >
                {#each group.links as link}
                  <a
                    href={link.href}
                    class="sidebar-nav-link"
                    class:sidebar-nav-link--active={isActive(link)}
                    tabindex={isCollapsed ? -1 : 0}
                  >
                    {link.label}
                  </a>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </nav>
    </div>
  </div>
</aside>
