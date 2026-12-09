import { defineParams } from '@sveltejs/kit/params';
import { CITY_MAP } from '#lib/utils/turkish.js';

export const params = defineParams({
  /**
   * Validates if the route parameter is a valid Turkish city slug.
   * Used by SvelteKit route matching [city_slug=city] to prevent collision with static routes.
   *
   * @param {string} param
   * @returns {string | undefined}
   */
  city(param) {
    return typeof param === 'string' && param.toLowerCase() in CITY_MAP ? param : undefined;
  },

  /**
   * Validates if the route parameter is a calendar date in YYYY-MM-DD format.
   * Used by SvelteKit route matching [date=day] to prevent collision with
   * other segments under [city_slug=city].
   *
   * Sadece FORMAT doğrular; takvimde olmayan tarihler (2026-02-30 gibi)
   * load() içinde NaiveDate/Date parse'ı ile 404'e düşürülür.
   *
   * @param {string} param
   * @returns {string | undefined}
   */
  day(param) {
    return typeof param === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(param) ? param : undefined;
  }
});
