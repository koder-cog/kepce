import { describe, it, expect, vi, beforeEach } from 'vitest';
import { initCodeBlockCopy } from './codeBlockCopy.js';

describe('initCodeBlockCopy DOM helper', () => {
  beforeEach(() => {
    document.body.innerHTML = '';
    Object.assign(navigator, {
      clipboard: {
        writeText: vi.fn().mockResolvedValue(undefined)
      }
    });
  });

  it('çalıştırılabilir kod bloğunu sarmalar, dil rozeti ve yalın kopyala butonu ekler', () => {
    document.body.innerHTML =
      '<pre data-lang="bash"><code>curl -s https://kepce.org/api</code></pre>';
    const cleanup = initCodeBlockCopy(document);

    const wrapper = document.querySelector('.code-block');
    expect(wrapper).toBeTruthy();
    expect(wrapper.classList.contains('code-block--output')).toBe(false);

    const langBadge = wrapper.querySelector('.code-block__lang');
    expect(langBadge).toBeTruthy();
    expect(langBadge.textContent).toBe('bash');

    const btn = wrapper.querySelector('.code-copy-btn');
    expect(btn).toBeTruthy();
    expect(btn.querySelector('.code-copy-btn__text')).toBeFalsy();
    expect(btn.getAttribute('aria-label')).toBe('Kodu kopyala');

    cleanup();
  });

  it('çıktı ve sonuç bloklarına kopyalama butonu eklemez, dili doğrudan yazar', () => {
    document.body.innerHTML =
      '<pre data-lang="json" data-output="true"><code>{"status": "approved"}</code></pre>';
    const cleanup = initCodeBlockCopy(document);

    const wrapper = document.querySelector('.code-block');
    expect(wrapper).toBeTruthy();
    expect(wrapper.classList.contains('code-block--output')).toBe(true);

    const langBadge = wrapper.querySelector('.code-block__lang');
    expect(langBadge).toBeTruthy();
    expect(langBadge.textContent).toBe('json');

    const btn = wrapper.querySelector('.code-copy-btn');
    expect(btn).toBeFalsy();

    cleanup();
  });

  it('kopyala butonuna tıklandığında panoya yazar ve kopyalandı durumuna geçer', async () => {
    document.body.innerHTML = '<pre data-lang="http"><code>GET /api/v1/menus</code></pre>';
    const cleanup = initCodeBlockCopy(document);

    const btn = document.querySelector('.code-copy-btn');
    btn.click();
    await Promise.resolve();

    expect(navigator.clipboard.writeText).toHaveBeenCalledWith('GET /api/v1/menus');
    expect(btn.classList.contains('code-copy-btn--copied')).toBe(true);
    expect(btn.getAttribute('aria-label')).toBe('Kopyalandı');

    cleanup();
  });
});
