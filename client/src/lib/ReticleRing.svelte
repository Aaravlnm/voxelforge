<script lang="ts">
    import { fade } from 'svelte/transition'; // ✅ fix 1

    // Props
    let { current, max } = $props<{ current: number; max: number }>();

    // --- SVG Geometry ---
    const radius = 20;
    const strokeWidth = 4;
    const size = (radius + strokeWidth) * 2;
    const center = size / 2;
    const circumference = 2 * Math.PI * radius;

    // --- Derived State ---
    let strokeOffset = $derived(() => {
        if (max <= 0) return circumference;
        const percent = Math.max(0, current / max);
        return (1 - percent) * circumference;
    });

    let isVisible = $derived(current > 0);
    let timerText = $derived(Math.ceil(current));
</script>

{#if isVisible}
    <div class="reticle-wrapper" transition:fade={{ duration: 200 }}>
        <svg
                viewBox="0 0 {size} {size}"
                style="width: {size}px; height: {size}px;"
        >
            <circle class="bg" r={radius} cx={center} cy={center} />
            <circle
                    class="progress"
                    r={radius}
                    cx={center}
                    cy={center}
                    stroke-dasharray={circumference}
                    stroke-dashoffset={strokeOffset()}
                    style="stroke-width: {strokeWidth}px;"
            />
        </svg>
        <span class="timer-text">{timerText}</span>
    </div>
{/if}

<style>
    .reticle-wrapper {
        position: fixed;
        top: 50%;
        left: 50%;
        transform: translate(-50%, -50%);
        z-index: 5;
        display: grid;
        place-items: center;
        pointer-events: none;
    }

    svg {
        transform: rotate(-90deg);
    }

    circle {
        fill: none;
    }

    .bg {
        stroke: rgba(0, 0, 0, 0.3);
    }

    .progress {
        stroke: var(--color-accent);
        transition: stroke-dashoffset 0.1s linear;
    }

    .timer-text {
        grid-row: 1 / 1;
        grid-column: 1 / 1;
        color: var(--color-text-primary);
        font-size: 1.1rem;
        font-weight: 600;
        text-shadow: 0 0 4px rgba(0, 0, 0, 0.5);
    }
</style>
