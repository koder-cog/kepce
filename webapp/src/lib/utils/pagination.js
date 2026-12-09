import { goto } from '$app/navigation';

/**
 * Verilen URL üzerinde `?sayfa=` sorgu parametresini güncelleyip yol + sorgu döner.
 * @param {string | URL} currentUrl
 * @param {number} newPage
 * @returns {string}
 */
export function buildPageUrl(currentUrl, newPage) {
  const url = currentUrl instanceof URL ? new URL(currentUrl.href) : new URL(currentUrl);
  if (newPage > 1) {
    url.searchParams.set('sayfa', String(newPage));
  } else {
    url.searchParams.delete('sayfa');
  }
  return url.pathname + url.search;
}

/**
 * Sayfa numarasını günceller ve `?sayfa=` parametresiyle SvelteKit gezintisi yapar.
 * @param {number} newPage
 * @param {(page: number) => void} setPage
 */
export function navigateToPage(newPage, setPage) {
  setPage(newPage);
  goto(buildPageUrl(window.location.href, newPage), { keepFocus: true, noScroll: false });
}
