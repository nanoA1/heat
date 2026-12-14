let activeEffect = null;

export function createEffect(fn) {
  const execute = () => {
    activeEffect = execute;
    try { fn(); } finally { activeEffect = null; }
  };
  execute();
}

export function createSignal(initialValue) {
  let value = initialValue;
  const subscribers = new Set();
  const read = () => {
    if (activeEffect) subscribers.add(activeEffect);
    return value;
  };
  const write = (next) => {
    value = typeof next === 'function' ? next(value) : next;
    subscribers.forEach((fn) => fn());
  };
  return [read, write];
}

export function createPersistedSignal(key, initialValue) {
  let saved = null;
  try { saved = localStorage.getItem(key); } catch {}
  const startVal = saved !== null ? JSON.parse(saved) : initialValue;
  const [read, write] = createSignal(startVal);
  const writePersisted = (next) => {
    write(next);
    try { localStorage.setItem(key, JSON.stringify(read())); } catch {}
  };
  return [read, writePersisted];
}

// React-Compatible Hooks
export const useState = createSignal;
export const useEffect = createEffect;

export function useMemo(fn) {
  const [get, set] = createSignal(undefined);
  createEffect(() => set(fn()));
  return get;
}

export function useRef(initialValue = null) {
  return { current: initialValue };
}

export function createContext(defaultValue) {
  const stack = [defaultValue];
  return {
    Provider({ value, children }) {
      stack.push(value);
      const out = Array.isArray(children) ? children : [children];
      stack.pop();
      return out;
    },
    _read: () => stack[stack.length - 1]
  };
}

export function useContext(ctx) {
  return ctx._read();
}
