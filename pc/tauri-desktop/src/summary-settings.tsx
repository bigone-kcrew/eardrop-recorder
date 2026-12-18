import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

type Info = { provider: string; url: string; model: string; timeout: number; headerName: string; keySaved: boolean };
function formSettings(form: HTMLFormElement, provider: string) {
  const data = new FormData(form);
  const field = (name: string) => String(data.get(name) || "");
  return {
    provider, url: field("url"), model: field("model"), key: field("key"), clearKey: data.has("clearKey"),
    timeout: Number(field("timeout")), headerName: field("headerName"), headerValue: field("headerValue"),
    clearHeader: data.has("clearHeader"),
  };
}

export function SummarySettings() {
  const [info, setInfo] = useState<Info>();
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  async function load(provider?: string) {
    try { setInfo(await invoke<Info>("summary_settings", { provider: provider ?? null })); }
    catch (error) { setStatus(String(error)); }
  }
  useEffect(() => { void load(); }, []);
  return <Card><CardHeader><CardTitle>AI 요약</CardTitle>
    <CardDescription>요약을 요청할 때 확인한 서버에 전사 내용을 보냅니다. Ollama나 사내 API는 직접 지정할 수 있습니다.</CardDescription>
    </CardHeader><CardContent className="space-y-3">
    {info && <form key={info.provider} className="space-y-3" onSubmit={async (event) => {
      event.preventDefault();
      const form = event.currentTarget;
      setBusy(true);
      try {
        await invoke("save_summary_settings", { value: formSettings(form, info.provider) });
        form.reset();
        await load();
        setStatus("요약 설정을 저장했습니다.");
      } catch (error) { setStatus(String(error)); }
      finally { setBusy(false); }
    }}>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className="grid gap-1 text-sm">공급자<select value={info.provider} onChange={(event) => void load(event.target.value)}>
          <option value="custom">직접 지정</option><option value="exaone">EXAONE</option><option value="nim">NVIDIA NIM</option><option value="openrouter">OpenRouter</option>
        </select></label>
        <label className="grid gap-1 text-sm">요청 제한 시간 (초)<input type="number" name="timeout" min={30} max={600} required defaultValue={info.timeout} /></label>
        <label className="grid gap-1 text-sm">서버 주소<input type="url" name="url" defaultValue={info.url} /></label>
        <label className="grid gap-1 text-sm">모델<input name="model" defaultValue={info.model} /></label>
        <label className="grid gap-1 text-sm">API 키<input type="password" name="key" autoComplete="off" placeholder={info.keySaved ? "저장된 키 사용" : "선택 입력"} /></label>
        <label className="flex items-end gap-2 pb-2 text-sm"><input type="checkbox" name="clearKey" /> 저장된 키 지우기</label>
      </div>
      <details><summary className="cursor-pointer text-sm">추가 인증 헤더</summary>
        <div className="mt-2 grid gap-3 sm:grid-cols-2">
          <label className="grid gap-1 text-sm">헤더 이름<input name="headerName" defaultValue={info.headerName} /></label>
          <label className="grid gap-1 text-sm">헤더 값<input name="headerValue" type="password" autoComplete="off" /></label>
          <label className="flex gap-2 text-sm"><input type="checkbox" name="clearHeader" /> 저장된 헤더 값 지우기</label>
        </div>
      </details>
      <div className="flex gap-2">
        <Button type="submit" disabled={busy}>요약 설정 저장</Button>
        <Button variant="outline" type="button" disabled={busy} onClick={async (event) => {
          const form = event.currentTarget.closest("form");
          if (!form?.reportValidity()) return;
          setBusy(true);
          try { await invoke("test_summary_connection", { value: formSettings(form, info.provider) }); setStatus("현재 입력값으로 연결 시험을 통과했습니다."); }
          catch (error) { setStatus(String(error)); }
          finally { setBusy(false); }
        }}>연결 시험</Button>
      </div>
    </form>}
    {status && <p role="status" className="break-words text-sm">{status}</p>}
  </CardContent></Card>;
}
