import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { KeyRound, Plus, Trash2 } from "lucide-react";
import { api, presence, type EnvVar } from "../api";
import { Button, cx, PageHeader } from "../ui";
import { StateLine } from "../components/StateLine";
import { environmentStateLine } from "../views/stateLines";
import { InlineError } from "../components/InlineError";
import { usePresenceWhy } from "../components/PresenceWhy";

/** Values are write-only and live in the Keychain: the page sees names, never values. */
export function EnvironmentPage() {
  const client = useQueryClient();
  const env = useQuery({ queryKey: ["env"], queryFn: api.env });
  const [adding, setAdding] = useState(false);
  const refresh = () => client.invalidateQueries({ queryKey: ["env"] });
  const retry = useMutation({ mutationFn: api.retrySecrets, onSettled: refresh });
  const migration = env.data?.migration;
  // EN-2, EN-3, EN-8, EN-11 (U1.4): without you at the window, the page says why once, and each control it gates points to it.
  const why = usePresenceWhy();
  return (
    <>
      <PageHeader
        title="Environment"
        subtitle="Variables for experiments that declare them (API keys, tokens). Values are kept in the macOS Keychain and never shown again."
        action={<Button disabled={!presence} onClick={() => setAdding(true)} describedBy={why.describedBy}><Plus size={15} aria-hidden="true" /> Add variable</Button>}
      />
      {/* U2.7: its line of state: how many variables, how many with a value stored. */}
      {env.data && env.data.variables.length > 0 && <StateLine className="mt-0 mb-6">{environmentStateLine({ variables: env.data.variables.length, withValue: env.data.variables.filter((v) => v.hasValue).length })}</StateLine>}
      {why.note && <div className="mb-4">{why.note}</div>}
      {env.data?.storeError && (
        <div className="mb-4 flex items-center justify-between gap-4 rounded-xl border border-red px-5 py-3 text-base">
          <span>Secrets are unavailable: {env.data.storeError}</span>
          <Button disabled={!presence || retry.isPending} onClick={() => retry.mutate()} describedBy={why.describedBy}>Ask the Keychain again</Button>
        </div>
      )}
      {migration?.moved && (
        <div className="mb-4 rounded-xl border border-border-variant px-5 py-3 text-sm">
          Moved {migration.moved.join(", ")} from the database into the {env.data?.store.kind === "keychain" ? "Keychain" : "secret store"}
          {migration.scrubbed ? "; no copy is left in the database file." : "; a copy may remain in the database file."}
          {migration.backupsWithPlaintext && migration.backupsWithPlaintext.length > 0 && (
            <> Older backups still hold them in plaintext: <span className="font-mono">{migration.backupsWithPlaintext.join(", ")}</span>. Delete them if you no longer need them.</>
          )}
        </div>
      )}
      {migration?.error && <div className="mb-4 rounded-xl border border-amber px-5 py-3 text-sm">Stored values were not moved and stay in the database: {migration.error}</div>}
      <div className="rounded-xl border border-border-variant px-5 py-3">
        <table className="w-full border-collapse">
          <tbody>
            {adding && <NewRow onDone={() => { setAdding(false); void refresh(); }} />}
            {env.data?.variables.map((v) => <Row key={v.key} variable={v} onChange={refresh} whyId={why.describedBy} />)}
          </tbody>
        </table>
      </div>
      <p className="mt-4 text-sm text-subtext">
        A run receives only the variables its experiment declares; agent chats receive none unless assigned. Handing a secret to a job needs the MROS window.
        Provider keys (Meta, Baseten, Modal) are on Providers &amp; Spending.
        {env.data && <> Stored in: {env.data.store.detail}.</>}
      </p>
    </>
  );
}

function Row({ variable, onChange, whyId }: { variable: EnvVar; onChange: () => void; whyId?: string }) {
  const [value, setValue] = useState("");
  const save = useMutation({ mutationFn: () => api.setEnv(variable.key, value), onSuccess: () => { setValue(""); onChange(); } });
  const remove = useMutation({ mutationFn: () => api.deleteEnv(variable.key), onSuccess: onChange });
  // EN-11 (U1.4): a failed delete says so under the value, as a failed save does; the row shows its
  // latest action's error, so each action clears the other's.
  const saveNow = () => {
    remove.reset();
    save.mutate();
  };
  const removeNow = () => {
    save.reset();
    remove.mutate();
  };
  const users = variable.usedBy.map((e) => e.slug);
  return (
    <tr className="border-b border-border-variant last:border-b-0 align-top">
      <td className="w-[34%] py-4 pe-4">
        <div className="font-mono text-base">{variable.key}</div>
        <div className="mt-0.5 text-xs text-subtext">
          {users.length > 0 ? `Declared by ${users.join(", ")}` : "No experiment declares it"}
          {variable.agents.length > 0 && ` · assigned to ${variable.agents.join(", ")}`}
        </div>
      </td>
      <td className="py-4">
        <div className={cx("mb-1 inline-flex items-center gap-1 text-xs", !variable.hasValue && "text-subtext")}>
          <KeyRound size={12} aria-hidden="true" className={variable.hasValue ? "text-green" : "text-subtext"} /> {variable.hasValue ? "Stored" : "Not set"}
        </div>
        <input
          aria-label={`Value for ${variable.key}`}
          type="password"
          autoComplete="off"
          value={value}
          disabled={!presence}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && value && saveNow()}
          onBlur={() => value && saveNow()}
          placeholder={variable.hasValue ? "replace…" : "value"}
          aria-describedby={whyId}
          className="w-full bg-transparent text-base placeholder:text-muted"
        />
        <InlineError small error={save.error ?? remove.error} />
      </td>
      <td className="w-10 py-4 text-end">
        {variable.hasValue && (
          <button type="button" aria-label={`Delete ${variable.key}`} aria-describedby={whyId} disabled={!presence} onClick={removeNow} className="group text-subtext disabled:opacity-40"><Trash2 size={16} aria-hidden="true" className="group-enabled:group-hover:text-red" /></button>
        )}
      </td>
    </tr>
  );
}

function NewRow({ onDone }: { onDone: () => void }) {
  const [key, setKey] = useState("");
  const [value, setValue] = useState("");
  const save = useMutation({ mutationFn: () => api.setEnv(key, value), onSuccess: onDone });
  return (
    <tr className="border-b border-border-variant">
      <td className="py-3 pe-4">
        <input autoFocus aria-label="Variable name" value={key} onChange={(e) => setKey(e.target.value.toUpperCase())} placeholder="NAME" className="w-full bg-transparent font-mono text-base placeholder:text-muted" />
        <InlineError small error={save.error} />
      </td>
      <td className="py-3">
        <input aria-label="Variable value" type="password" autoComplete="off" value={value} onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === "Enter" && key && save.mutate()} placeholder="value" className="w-full bg-transparent text-base placeholder:text-muted" />
      </td>
      <td className="py-3 text-end">
        <Button variant="primary" disabled={!key || !value || save.isPending} onClick={() => save.mutate()}>Save</Button>
      </td>
    </tr>
  );
}
