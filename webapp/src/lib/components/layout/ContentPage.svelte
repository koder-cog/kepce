<script>
  import '@/styles/pages/_content.css';
  import { page } from '$app/stores';
  import DocumentActions from '$lib/components/features/docs/DocumentActions.svelte';

  /**
   * Statik içerik sayfaları ve dokümantasyon için standart şablon.
   */
  let {
    title,
    dateLabel = null,
    archiveLink = null,
    isArchived = false,
    meta = null,
    breadcrumbs = null,
    markdownUrl = null,
    showActions = null,
    children
  } = $props();

  let pathname = $derived($page.url?.pathname || '');
  let isApiRoute = $derived(pathname === '/api' || pathname.startsWith('/api/'));

  let effectiveBreadcrumbs = $derived.by(() => {
    if (breadcrumbs) return breadcrumbs;
    if (isApiRoute) {
      if (pathname === '/api') {
        return [{ href: '/', label: 'Ana Sayfa' }, { label: 'API Kılavuzu' }];
      }
      return [
        { href: '/', label: 'Ana Sayfa' },
        { href: '/api', label: 'API Kılavuzu' },
        { label: title }
      ];
    }
    return null;
  });

  let effectiveMarkdownUrl = $derived.by(() => {
    if (markdownUrl) return markdownUrl;
    if (isApiRoute) {
      if (pathname === '/api') return '/api.md.txt';
      const cleanPath = pathname.replace(/^\/api\//, '');
      return `/api/${cleanPath}.md.txt`;
    }
    return null;
  });

  let shouldShowActions = $derived(showActions !== null ? showActions : isApiRoute);
</script>

<article class="content-page">
  <header class="content-page__header">
    {#if effectiveBreadcrumbs && effectiveBreadcrumbs.length > 0}
      <nav class="content-page__breadcrumbs" aria-label="Sayfa hiyerarşisi">
        <ol class="content-page__breadcrumbs-list">
          {#each effectiveBreadcrumbs as crumb, i}
            <li class="content-page__breadcrumb-item">
              {#if crumb.href && i < effectiveBreadcrumbs.length - 1}
                <a href={crumb.href} class="content-page__breadcrumb-link">{crumb.label}</a>
                <span class="content-page__breadcrumb-sep" aria-hidden="true">/</span>
              {:else}
                <span class="content-page__breadcrumb-current" aria-current="page"
                  >{crumb.label}</span
                >
              {/if}
            </li>
          {/each}
        </ol>
      </nav>
    {/if}

    <div class="content-page__title-row">
      <h1 class="content-page__title">{title}</h1>
      {#if shouldShowActions}
        <DocumentActions {title} markdownUrl={effectiveMarkdownUrl} />
      {/if}
    </div>

    {#if meta || dateLabel || archiveLink || isArchived}
      <div class="content-page__meta">
        {#if meta}
          {@render meta()}
        {:else}
          {#if dateLabel}
            <time class="content-page__date">{dateLabel}</time>
          {/if}
          {#if archiveLink && !isArchived}
            <a href={archiveLink} class="content-page__archive-link">Geçmiş sürümler</a>
          {/if}
          {#if isArchived && archiveLink}
            <div class="content-page__archive-notice">
              Bu bir arşivlenmiş sürümdür. <a href={archiveLink} class="text-link"
                >Tüm sürümleri görüntüleyin</a
              >.
            </div>
          {/if}
        {/if}
      </div>
    {/if}
  </header>
  <div class="content-page__body">
    {@render children()}
  </div>
</article>
