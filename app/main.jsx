import { useHeat, Show, For, render } from '/@heat/dom.js';
import './style.css';

function App() {
  const [count, setCount] = useHeat(0, 'counter');
  const [tasks, setTasks] = useHeat(['Compile Rust in <1ms', 'Ship Heat v0.2'], 'tasks');
  const [input, setInput] = useHeat('', 'input');

  const addTask = () => {
    if (!input().trim()) return;
    setTasks([...tasks(), input()]);
    setInput('');
  };

  return (
    <div className="card">
      <h1>🔥 Heat Framework</h1>
      <p>Live Counter: <strong>{count}</strong></p>
      <button onClick={() => setCount(count() + 1)}>Increment</button>

      <Show when={() => count() >= 5}>
        <p style="color: #ffb700;">⚡ Blazing! You hit 5+ clicks!</p>
      </Show>

      <hr style="border-color: #2a2f3a; margin: 1.5rem 0;" />

      <div style="display: flex; gap: 0.5rem;">
        <input
          value={input}
          onInput={(e) => setInput(e.target.value)}
          placeholder="New task..."
          style="flex: 1; padding: 0.5rem; border-radius: 6px; border: 1px solid #333; background: #0f1115; color: white;"
        />
        <button onClick={addTask}>Add</button>
      </div>

      <ul>
        <For each={tasks}>
          {(task) => <li>{task}</li>}
        </For>
      </ul>
    </div>
  );
}

render(App, document.getElementById('root'));
