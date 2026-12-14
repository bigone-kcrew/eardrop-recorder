import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

export type Folders = { recordings: string; output: string; firmware: string; default_recordings: boolean };
const names = { recordings: "받은 녹음", output: "전사 결과 · 회의록", firmware: "펌웨어 · 백업" };
type Kind = keyof typeof names;
export const fileIn = (folder: string, file: string) => folder + (folder.includes("\\") ? "\\" : "/") + file;

export function FolderSettings({ folders, onChange }: { folders?: Folders; onChange: (value: Folders) => void }) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function change(kind?: Kind) {
    setBusy(true);
    setError("");
    try {
      const picked = kind && await open({ directory: true, title: names[kind], defaultPath: folders?.[kind] });
      if (kind && typeof picked !== "string") return;
      const choices = kind ? {
        recordings: folders?.default_recordings ? null : folders?.recordings,
        output: folders?.output,
        firmware: folders?.firmware,
        [kind]: picked,
      } : {};
      onChange(await invoke<Folders>("set_folders", { choices }));
    } catch (failure) { setError(String(failure)); }
    finally { setBusy(false); }
  }

  return <Card>
    <CardHeader><CardTitle>저장 위치</CardTitle><CardDescription>다음에 저장하거나 열 때 이 폴더를 사용합니다. 기존 파일은 원래 위치에 있습니다.</CardDescription></CardHeader>
    <CardContent className="space-y-3">
      {(Object.keys(names) as Kind[]).map((kind) => <div key={kind} className="flex flex-wrap items-center justify-between gap-2 border-b pb-2">
        <div className="min-w-0"><p className="text-sm font-medium">{names[kind]}</p><p className="break-all text-sm text-muted-foreground">{folders?.[kind] ?? "폴더 확인 필요"}</p></div>
        <Button variant="outline" size="sm" disabled={busy} onClick={() => void change(kind)}>폴더 선택</Button>
      </div>)}
      <Button variant="outline" size="sm" disabled={busy} onClick={() => void change()}>기본 위치로 되돌리기</Button>
      {error && <p role="alert" className="text-sm">{error}</p>}
    </CardContent>
  </Card>;
}
