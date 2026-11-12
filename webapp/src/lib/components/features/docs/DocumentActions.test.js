import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, fireEvent, waitFor } from '@testing-library/svelte';
import DocumentActions from './DocumentActions.svelte';

describe('DocumentActions Component', () => {
  beforeEach(() => {
    Object.assign(navigator, {
      clipboard: {
        writeText: vi.fn().mockResolvedValue(undefined)
      }
    });
  });

  it('iki bağımsız aksiyon butonunu yalın ikon olarak gösterir', () => {
    const { container } = render(DocumentActions, {
      title: 'Açık API',
      markdownUrl: '/api.md.txt'
    });

    const copyBtn = container.querySelector('.doc-action-btn--copy');
    expect(copyBtn).toBeTruthy();
    expect(copyBtn.getAttribute('aria-label')).toBe('Markdown olarak kopyala');
    // Buton içinde metin bulunmamalı, yalnızca ikon olmalıdır
    expect(copyBtn.querySelector('.doc-action-btn__text')).toBeFalsy();

    const viewLink = container.querySelector('.doc-action-btn--view');
    expect(viewLink).toBeTruthy();
    expect(viewLink.getAttribute('aria-label')).toBe('Markdown olarak görüntüle');
    expect(viewLink.getAttribute('href')).toBe('/api.md.txt');
    expect(viewLink.getAttribute('target')).toBe('_blank');
    expect(viewLink.querySelector('.doc-action-btn__text')).toBeFalsy();
  });

  it('Markdown Kopyala butonu tıklandığında panoya yazar', async () => {
    globalThis.fetch = vi.fn().mockResolvedValue({
      ok: true,
      text: () => Promise.resolve('# Test Markdown')
    });

    const { container } = render(DocumentActions, {
      title: 'Test Başlık',
      markdownUrl: '/test.md.txt'
    });

    const copyBtn = container.querySelector('.doc-action-btn--copy');
    await fireEvent.click(copyBtn);

    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith('# Test Markdown');
    });
  });
});
