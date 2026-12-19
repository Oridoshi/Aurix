<script lang="ts">
  import { aurix, computeEqResponseDb, type MixerStrip } from "../stores/aurix.svelte";

  interface Props {
    strip: MixerStrip;
    height?: number;
  }

  let { strip, height = 48 }: Props = $props();
  let canvasEl = $state<HTMLCanvasElement | undefined>(undefined);

  function draw() {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    const dpr = window.devicePixelRatio || 1;
    canvasEl.width = Math.round(rect.width * dpr);
    canvasEl.height = Math.round(rect.height * dpr);
    const ctx = canvasEl.getContext("2d");
    if (!ctx) return;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const w = rect.width;
    const h = rect.height;
    ctx.clearRect(0, 0, w, h);

    // Ligne 0 dB
    ctx.strokeStyle = getComputedStyle(document.documentElement)
      .getPropertyValue("--grid-zero")
      .trim();
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, h / 2);
    ctx.lineTo(w, h / 2);
    ctx.stroke();

    // Courbe de réponse
    ctx.beginPath();
    const steps = 60;
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      const freq = 20 * Math.pow(1000, t);
      const db = computeEqResponseDb(strip.eq, freq, aurix.bypass);
      const x = t * w;
      const y = h / 2 - (db / 16) * (h * 0.44);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }

    const accent = aurix.bypass ? "#6B7280" : strip.accent;
    ctx.strokeStyle = accent;
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.lineTo(w, h);
    ctx.lineTo(0, h);
    ctx.closePath();
    const grad = ctx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, accent + "44");
    grad.addColorStop(1, accent + "00");
    ctx.fillStyle = grad;
    ctx.fill();
  }

  $effect(() => {
    // Dépendances réactives pour redessiner automatiquement
    void aurix.eqVersion;
    void aurix.theme;
    void aurix.bypass;
    void strip.accent;
    void strip.appliedProfile;
    draw();
  });

  $effect(() => {
    if (!canvasEl) return;
    const ro = new ResizeObserver(() => draw());
    ro.observe(canvasEl);
    return () => ro.disconnect();
  });
</script>

<canvas
  bind:this={canvasEl}
  class="mini-eq-canvas"
  style="height: {height}px;"
></canvas>

<style>
  .mini-eq-canvas {
    width: 100%;
    display: block;
  }
</style>
