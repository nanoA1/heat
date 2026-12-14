// runtime/heat-packages.js — Built-in @heat/axios & @heat/supabase

// ==========================================
// 1. @heat/axios — Axios-Compatible HTTP Client
// ==========================================
function createHttpClient(defaults = {}) {
  const request = async (method, url, data = null, config = {}) => {
    const baseURL = config.baseURL || defaults.baseURL || '';
    const headers = {
      'Content-Type': 'application/json',
      ...(defaults.headers || {}),
      ...(config.headers || {}),
    };

    const options = { method, headers };
    if (data && method !== 'GET') {
      options.body = JSON.stringify(data);
    }

    const res = await fetch(baseURL + url, options);
    const responseData = await res.json().catch(() => null);

    if (!res.ok) {
      const err = new Error(`Request failed with status ${res.status}`);
      err.response = { status: res.status, data: responseData };
      throw err;
    }

    return { data: responseData, status: res.status, headers: res.headers };
  };

  return {
    create: (cfg) => createHttpClient(cfg),
    get: (url, config) => request('GET', url, null, config),
    post: (url, data, config) => request('POST', url, data, config),
    put: (url, data, config) => request('PUT', url, data, config),
    delete: (url, config) => request('DELETE', url, null, config),
  };
}

export const axios = createHttpClient();
export default axios;

// ==========================================
// 2. @heat/supabase — Zero-Dependency Supabase Client
// ==========================================
export function createClient(supabaseUrl, supabaseKey) {
  const baseHeaders = {
    apikey: supabaseKey,
    Authorization: `Bearer ${supabaseKey}`,
    'Content-Type': 'application/json',
  };

  return {
    auth: {
      async signUp({ email, password }) {
        const res = await fetch(`${supabaseUrl}/auth/v1/signup`, {
          method: 'POST',
          headers: baseHeaders,
          body: JSON.stringify({ email, password }),
        });
        const data = await res.json();
        return res.ok ? { data, error: null } : { data: null, error: data };
      },
      async signInWithPassword({ email, password }) {
        const res = await fetch(`${supabaseUrl}/auth/v1/token?grant_type=password`, {
          method: 'POST',
          headers: baseHeaders,
          body: JSON.stringify({ email, password }),
        });
        const data = await res.json();
        if (res.ok && data.access_token) {
          localStorage.setItem('heat_sb_token', data.access_token);
        }
        return res.ok ? { data, error: null } : { data: null, error: data };
      },
      async signOut() {
        localStorage.removeItem('heat_sb_token');
        return { error: null };
      },
    },
    from(table) {
      let query = `${supabaseUrl}/rest/v1/${table}?select=*`;
      const token = localStorage.getItem('heat_sb_token') || supabaseKey;
      const authHeaders = { ...baseHeaders, Authorization: `Bearer ${token}` };

      return {
        select(columns = '*') {
          query = `${supabaseUrl}/rest/v1/${table}?select=${columns}`;
          return this;
        },
        eq(col, val) {
          query += `&${col}=eq.${encodeURIComponent(val)}`;
          return this;
        },
        async then(resolve) {
          const res = await fetch(query, { headers: authHeaders });
          const data = await res.json();
          resolve(res.ok ? { data, error: null } : { data: null, error: data });
        },
        async insert(rows) {
          const res = await fetch(`${supabaseUrl}/rest/v1/${table}`, {
            method: 'POST',
            headers: { ...authHeaders, Prefer: 'return=representation' },
            body: JSON.stringify(rows),
          });
          const data = await res.json();
          return res.ok ? { data, error: null } : { data: null, error: data };
        },
      };
    },
  };
}
