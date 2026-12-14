import { createEffect } from '/@heat/std.js';

export function h(tag, props, ...children) {
  if (typeof tag === 'function') {
    return tag({ ...(props || {}), children });
  }

  const el = document.createElement(tag);

  if (props) {
    for (const [key, val] of Object.entries(props)) {
      if (key === 'ref') {
        if (typeof val === 'function') val(el);
        else if (val && typeof val === 'object') val.current = el;
      } else if (key.startsWith('on') && typeof val === 'function') {
        el.addEventListener(key.slice(2).toLowerCase(), val);
      } else if (key === 'className') {
        if (typeof val === 'function') createEffect(() => { el.className = val(); });
        else el.className = val;
      } else if (key === 'style' && typeof val === 'object') {
        Object.assign(el.style, val);
      } else if (key === 'value' || key === 'checked') {
        if (typeof val === 'function') createEffect(() => { el[key] = val(); });
        else el[key] = val;
      } else if (typeof val === 'function') {
        createEffect(() => el.setAttribute(key, val()));
      } else if (val !== false && val != null) {
        el.setAttribute(key, val === true ? '' : val);
      }
    }
  }

  const appendChild = (child) => {
    if (Array.isArray(child)) {
      child.forEach(appendChild);
    } else if (typeof child === 'function') {
      const marker = document.createTextNode('');
      el.appendChild(marker);
      let currentNodes = [marker];
      createEffect(() => {
        const res = child();
        const nextNodes = [];
        const add = (item) => {
          if (Array.isArray(item)) item.forEach(add);
          else if (item instanceof Node) nextNodes.push(item);
          else nextNodes.push(document.createTextNode(item == null ? '' : String(item)));
        };
        add(res);
        if (nextNodes.length === 0) nextNodes.push(document.createTextNode(''));
        const parent = currentNodes[0].parentNode;
        if (parent) {
          nextNodes.forEach((n) => parent.insertBefore(n, currentNodes[0]));
          currentNodes.forEach((n) => parent.removeChild(n));
        }
        currentNodes = nextNodes;
      });
    } else if (child instanceof Node) {
      el.appendChild(child);
    } else if (child != null && child !== false) {
      el.appendChild(document.createTextNode(String(child)));
    }
  };

  children.forEach(appendChild);
  return el;
}

export function ErrorBoundary({ fallback, children }) {
  try {
    return typeof children === 'function' ? children() : children;
  } catch (err) {
    return typeof fallback === 'function' ? fallback(err) : (fallback || document.createTextNode('Render Error'));
  }
}

export function Suspense({ fallback, children }) {
  const wrapper = document.createElement('div');
  const resolved = typeof children === 'function' ? children() : children;
  if (resolved instanceof Promise) {
    if (fallback) wrapper.appendChild(typeof fallback === 'function' ? fallback() : fallback);
    resolved.then((node) => {
      wrapper.innerHTML = '';
      wrapper.appendChild(node);
    });
  } else if (Array.isArray(resolved)) {
    resolved.forEach((n) => n && wrapper.appendChild(n));
  } else if (resolved) {
    wrapper.appendChild(resolved);
  }
  return wrapper;
}

export function render(component, container) {
  container.innerHTML = '';
  const node = typeof component === 'function' ? component() : component;
  container.appendChild(node);
}
