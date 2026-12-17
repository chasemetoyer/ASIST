// U1.7 (docs/U1-7-PERFORMANCE.md §3.1): the markdown renderer and its parsers, their own module, so they load
// with the first message that needs them, not with the app.
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

export default function Markdown({ children }: { children: string }) {
  return <ReactMarkdown remarkPlugins={[remarkGfm]}>{children}</ReactMarkdown>;
}
