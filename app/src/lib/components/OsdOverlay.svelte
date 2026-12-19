<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import appIcon from "../../../src-tauri/icons/icon.png";

  const params = new URLSearchParams(window.location.search);
  let title = $state(params.get("t") ?? "Aurix");
  let detail = $state(params.get("d") ?? "");

  onMount(() => {
    let unlisten: (() => void) | undefined;
    void listen<{ title: string; detail: string }>("osd-update", (e) => {
      title = e.payload.title;
      detail = e.payload.detail;
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  });
</script>

<div class="osd-card">
  <img src={appIcon} alt="Aurix" class="osd-logo" />
  <div class="osd-text">
    <div class="osd-title">{title}</div>
    <div class="osd-detail">{detail}</div>
  </div>
</div>

<style>
  .osd-card {
    height: 100vh;
    width: 100vw;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    background: rgba(18, 21, 28, 0.96);
    color: #f8fafc;
    border: 1px solid rgba(255, 94, 26, 0.55);
    box-sizing: border-box;
    user-select: none;
  }

  .osd-logo {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    flex-shrink: 0;
  }

  .osd-text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .osd-title {
    font-size: 10.5px;
    font-weight: 700;
    color: #ff7a42;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .osd-detail {
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
