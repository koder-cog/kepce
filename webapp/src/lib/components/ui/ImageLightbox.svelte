<script>
  import { icon } from '$lib/components/ui/icons.js';

  let {
    isOpen = false,
    src = '',
    alt = '',
    title = '',
    subtitle = '',
    originalUrl = '',
    onClose = () => {}
  } = $props();

  $effect(() => {
    if (!isOpen) return;
    const handleKeydown = (e) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeydown);
    return () => window.removeEventListener('keydown', handleKeydown);
  });
</script>

{#if isOpen && src}
  <div class="c-lightbox-backdrop" onclick={onClose} role="presentation" tabindex="-1">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="c-lightbox-content"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
      role="dialog"
      aria-modal="true"
      aria-label={title || 'Görsel Önizleme'}
      tabindex="-1"
    >
      <button
        type="button"
        class="c-lightbox-close"
        onclick={onClose}
        aria-label="Kapat"
        title="Kapat (Esc)"
      >
        {@html icon('close', 18)}
      </button>

      <div class="c-lightbox-img-wrap">
        <img {src} alt={alt || title || 'Görsel önizleme'} class="c-lightbox-img" />
      </div>

      {#if title || subtitle || originalUrl}
        <div class="c-lightbox-sidebar">
          {#if title}
            <h3 class="c-lightbox-title">{title}</h3>
          {/if}
          {#if subtitle}
            <p class="c-lightbox-subtitle">{subtitle}</p>
          {/if}

          {#if originalUrl}
            <div class="c-lightbox-actions">
              <a
                href={originalUrl}
                target="_blank"
                rel="noopener noreferrer"
                class="btn btn--secondary btn--block"
              >
                Yeni Sekmede Aç
              </a>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}
