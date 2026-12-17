// U1.2's component gallery: one story at a time, `/?story=<name>&theme=<light|dark>`, on the theme's
// base. Without a story, the list of stories (for the tests and for looking).
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./gallery.css";
// As the app's main.tsx does: without React Flow's own stylesheet its nodes aren't placed or drawn.
import "@xyflow/react/dist/style.css";
import { FIXTURES, STORIES } from "./stories";

const params = new URLSearchParams(location.search);
const name = params.get("story");
// A fixture (U1.8's gate) is drawn the same way, but never listed: it has no baseline.
const story = name ? (STORIES[name] ?? FIXTURES[name]) : undefined;

function Gallery() {
  if (!story) {
    return (
      <main className="p-6 text-text">
        <h1 className="m-0 mb-3 text-xl font-semibold">Stories</h1>
        <ul data-stories>{Object.keys(STORIES).map((s) => <li key={s}><a href={`?story=${s}`}>{s}</a></li>)}</ul>
      </main>
    );
  }
  return (
    <main className="min-h-full bg-background p-6 text-text">
      <div id="story" data-story={name} className="inline-block max-w-[1100px] min-w-[320px]">{story()}</div>
    </main>
  );
}

document.body.style.overflow = "auto";
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Gallery />
  </StrictMode>,
);
