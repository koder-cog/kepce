import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { initCodeSelection } from './codeSelection.js';

describe('initCodeSelection', () => {
  let cleanup;
  let p;
  let code;
  let textNode;

  beforeEach(() => {
    document.body.innerHTML = `
      <p id="paragraf">
        Normal metin ve ardından <code id="kod">GET /api/v1/menus</code> devam metni.
      </p>
    `;
    p = document.getElementById('paragraf');
    code = document.getElementById('kod');
    textNode = p.firstChild;
    cleanup = initCodeSelection();
  });

  afterEach(() => {
    if (cleanup) cleanup();
    document.body.innerHTML = '';
  });

  it('kod öğesine tek veya çift tıklandığında preventDefault çağırmaz', () => {
    const event1 = new MouseEvent('mousedown', { bubbles: true, cancelable: true, detail: 1 });
    const spy1 = vi.spyOn(event1, 'preventDefault');
    code.dispatchEvent(event1);
    expect(spy1).not.toHaveBeenCalled();

    const event2 = new MouseEvent('mousedown', { bubbles: true, cancelable: true, detail: 2 });
    const spy2 = vi.spyOn(event2, 'preventDefault');
    code.dispatchEvent(event2);
    expect(spy2).not.toHaveBeenCalled();
  });

  it('kod öğesine üç kez tıklandığında preventDefault çağırır ve yalnızca kod içeriğini seçer', () => {
    const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true, detail: 3 });
    const spy = vi.spyOn(event, 'preventDefault');

    code.dispatchEvent(event);

    expect(spy).toHaveBeenCalled();
    const sel = window.getSelection();
    expect(sel.rangeCount).toBeGreaterThan(0);
    const range = sel.getRangeAt(0);
    expect(range.commonAncestorContainer).toBe(code);
  });

  it('kod dışındaki paragrafa üç kez tıklandığında preventDefault çağırmaz', () => {
    const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true, detail: 3 });
    const spy = vi.spyOn(event, 'preventDefault');

    p.dispatchEvent(event);

    expect(spy).not.toHaveBeenCalled();
  });

  it('cleanup fonksiyonu dinleyiciyi kaldırır', () => {
    cleanup();
    cleanup = null;

    const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true, detail: 3 });
    const spy = vi.spyOn(event, 'preventDefault');

    code.dispatchEvent(event);

    expect(spy).not.toHaveBeenCalled();
  });
});
