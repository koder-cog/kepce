import { redirect } from '@sveltejs/kit';
import { API_INTERNAL } from '$lib/server/api.js';

export async function load({ cookies }) {
  const token = cookies.get('kepce_token');
  if (!token) {
    throw redirect(302, '/');
  }

  try {
    const res = await fetch(`${API_INTERNAL}/api/v1/auth/me`, {
      headers: {
        Accept: 'application/json',
        Cookie: `kepce_token=${token}`
      },
      signal: AbortSignal.timeout(1500)
    });

    if (!res.ok) {
      throw redirect(302, '/');
    }

    const user = await res.json();
    if (user?.role !== 'admin') {
      throw redirect(302, '/');
    }

    return { moderator: user };
  } catch (err) {
    if (err?.status === 302) {
      throw err;
    }
    throw redirect(302, '/');
  }
}
