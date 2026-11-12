/**
 * Satır içi veya blok code öğelerine üç kez tıklandığında yalnızca kod
 * metnini seçer. Normal metne veya paragrafa üç kez tıklandığında ise
 * tarayıcının varsayılan paragraf seçme davranışını aynen korur.
 *
 * @returns {() => void} Olay dinleyicisini temizleyen kaldırma fonksiyonu
 */
export function initCodeSelection() {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return () => {};
  }

  function handleMouseDown(e) {
    // e.detail >= 3 üçlü veya daha fazla ardışık tıklamayı ifade eder
    if (e.detail < 3) return;

    // Tıklanan hedef veya ebeveyni bir <code> etiketi mi?
    const target = e.target;
    if (!target || typeof target.closest !== 'function') return;

    const codeEl = target.closest('code');
    if (!codeEl) {
      // Kod öğesi dışında: hiçbir şeye müdahale etme,
      // tarayıcının tüm paragrafı seçme varsayılanı çalışır.
      return;
    }

    // Kod içindeyse: tarayıcının tüm paragrafı seçmesini engelle
    e.preventDefault();

    const selection = window.getSelection();
    if (!selection) return;

    const range = document.createRange();
    range.selectNodeContents(codeEl);
    selection.removeAllRanges();
    selection.addRange(range);
  }

  window.addEventListener('mousedown', handleMouseDown);

  return () => {
    window.removeEventListener('mousedown', handleMouseDown);
  };
}
