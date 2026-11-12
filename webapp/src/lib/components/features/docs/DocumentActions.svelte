<script>
  import { icon } from '$lib/components/ui/icons.js';
  import { showToast } from '$lib/components/ui/toast.js';
  import { htmlToMarkdown } from '$lib/domain/docs/htmlToMarkdown.js';

  let { title = '', markdownUrl = '' } = $props();

  let isCopied = $state(false);
  let isCopying = $state(false);
  let containerRef = $state(null);

  async function copyMarkdown() {
    if (isCopying) return;
    isCopying = true;
    try {
      let md = '';

      // Google Developers stili: Sayfanın resmi Markdown kaynağı varsa doğrudan kaynaktan çek
      if (markdownUrl && typeof window !== 'undefined' && window.location?.origin) {
        try {
          const targetUrl = markdownUrl.startsWith('http')
            ? markdownUrl
            : new URL(markdownUrl, window.location.origin).href;
          const res = await fetch(targetUrl);
          if (res.ok) {
            md = await res.text();
          }
        } catch (_) {
          // Ağ hatası durumunda yerel dönüştürücüye geç
        }
      }

      // Kaynak çekilemediyse veya URL tanımlı değilse sayfa gövdesini dönüştür
      if (!md) {
        const bodyEl =
          containerRef?.closest('.content-page')?.querySelector('.content-page__body') ||
          containerRef?.closest('article') ||
          document.querySelector('.content-page__body');
        md = htmlToMarkdown(bodyEl ? bodyEl.innerHTML : '', title);
      }

      if (!md || !md.trim()) {
        throw new Error('İçerik bulunamadı');
      }

      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(md);
      } else {
        const textarea = document.createElement('textarea');
        textarea.value = md;
        textarea.style.position = 'fixed';
        textarea.style.opacity = '0';
        document.body.appendChild(textarea);
        textarea.select();
        document.execCommand('copy');
        document.body.removeChild(textarea);
      }

      isCopied = true;
      showToast('Markdown panoya kopyalandı');
      setTimeout(() => {
        isCopied = false;
      }, 2000);
    } catch (err) {
      showToast('Kopyalama sırasında bir hata oluştu');
    } finally {
      isCopying = false;
    }
  }
</script>

<div class="content-page__actions" bind:this={containerRef}>
  <button
    type="button"
    class="doc-action-btn doc-action-btn--copy"
    onclick={copyMarkdown}
    disabled={isCopying}
    aria-label="Markdown olarak kopyala"
    title="Markdown olarak kopyala"
  >
    <span class="doc-action-btn__icon">
      {@html icon(isCopied ? 'check' : 'copy', 16)}
    </span>
  </button>

  {#if markdownUrl}
    <a
      href={markdownUrl}
      target="_blank"
      rel="noopener noreferrer"
      class="doc-action-btn doc-action-btn--view"
      aria-label="Markdown olarak görüntüle"
      title="Markdown olarak görüntüle"
    >
      <span class="doc-action-btn__icon">
        {@html icon('externalLink', 16)}
      </span>
    </a>
  {/if}
</div>
