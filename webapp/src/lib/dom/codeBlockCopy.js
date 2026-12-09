import { icon } from '#lib/components/ui/icons.js';

/**
 * Sayfadaki kod bloklarını başlık çubuğu, dil belirteci ve kopyalama aksiyonuyla donatır.
 *
 * Kurallar:
 * 1. Çalıştırılabilir kod blokları (bash, curl, http, python vb.) kopyalanabilir tutulur.
 * 2. Örnek sonuç ve çıktı blokları (JSON yanıtları, terminal çıktıları) salt okunurdur; kopyalama butonu eklenmez.
 * 3. Her bloğun sol üstünde dil veya çıktı rozeti (.code-block__lang) gösterilir.
 * 4. Kopyalama butonu başlık çubuğunda (.code-block__header) yer aldığından, kod metni kayarken butonun altına sızamaz.
 *
 * @param {HTMLElement|Document} [root=document]
 * @returns {() => void} Temizleme fonksiyonu
 */
export function initCodeBlockCopy(root = typeof document !== 'undefined' ? document : null) {
  if (!root || typeof window === 'undefined') return () => {};

  function enhanceCodeBlocks() {
    const preBlocks = root.querySelectorAll('pre');
    for (const pre of preBlocks) {
      if (pre.dataset.hasCopyBtn === 'true' || pre.closest('.code-block')) continue;

      const codeEl = pre.querySelector('code');
      if (!codeEl) continue;

      pre.dataset.hasCopyBtn = 'true';

      const isOutput =
        pre.dataset.output === 'true' ||
        pre.classList.contains('code-output') ||
        pre.classList.contains('is-output');

      // Dil tespiti: Türkçe I/İ karakter bozulmasını önlemek için küçük harf kullanılır
      const lang = (
        pre.dataset.lang ||
        codeEl.className.match(/language-([a-zA-Z0-9_-]+)/)?.[1] ||
        (isOutput ? 'json' : '')
      )
        .trim()
        .toLowerCase();

      const langDisplay = lang || (isOutput ? 'çıktı' : 'kod');

      const wrapper = document.createElement('div');
      wrapper.className = 'code-block';
      if (isOutput) wrapper.classList.add('code-block--output');

      const header = document.createElement('div');
      header.className = 'code-block__header';

      const langBadge = document.createElement('span');
      langBadge.className = 'code-block__lang';
      langBadge.textContent = langDisplay;
      header.appendChild(langBadge);

      if (!isOutput) {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'code-copy-btn';
        btn.setAttribute('aria-label', 'Kodu kopyala');
        btn.title = 'Kodu kopyala';
        btn.innerHTML = `<span class="code-copy-btn__icon">${icon('copy', 14)}</span>`;

        btn.addEventListener('click', async (e) => {
          e.stopPropagation();
          const textToCopy = (codeEl.innerText || codeEl.textContent || '').trim();
          if (!textToCopy) return;

          try {
            if (navigator.clipboard && navigator.clipboard.writeText) {
              await navigator.clipboard.writeText(textToCopy);
            } else {
              const textarea = document.createElement('textarea');
              textarea.value = textToCopy;
              textarea.style.position = 'fixed';
              textarea.style.opacity = '0';
              document.body.appendChild(textarea);
              textarea.select();
              document.execCommand('copy');
              document.body.removeChild(textarea);
            }

            btn.classList.add('code-copy-btn--copied');
            btn.innerHTML = `<span class="code-copy-btn__icon">${icon('check', 14)}</span>`;
            btn.setAttribute('aria-label', 'Kopyalandı');

            setTimeout(() => {
              btn.classList.remove('code-copy-btn--copied');
              btn.innerHTML = `<span class="code-copy-btn__icon">${icon('copy', 14)}</span>`;
              btn.setAttribute('aria-label', 'Kodu kopyala');
            }, 2000);
          } catch (err) {
            // Panoya erişim engeli
          }
        });

        header.appendChild(btn);
      }

      if (pre.parentNode) {
        pre.parentNode.insertBefore(wrapper, pre);
        wrapper.appendChild(header);
        wrapper.appendChild(pre);
      }
    }
  }

  enhanceCodeBlocks();

  let observer = null;
  if (typeof MutationObserver !== 'undefined' && root.body) {
    observer = new MutationObserver(() => {
      enhanceCodeBlocks();
    });
    observer.observe(root.body, { childList: true, subtree: true });
  }

  return () => {
    if (observer) {
      observer.disconnect();
    }
  };
}
