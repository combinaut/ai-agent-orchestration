<script setup lang="ts">
import KitBar from "#app/kit/KitBar.vue";
import { useScrolled } from "#app/kit/useScrolled.ts";
import { curve, isCalm } from "#app/kit/spring.ts";
import { kPage } from "konsta/vue";
import { useTemplateRef } from "vue";

const FARTHEST_PX = 900;

defineProps<{ title: string }>();
const screen = useTemplateRef<HTMLElement>("screen");
const { scrolled, follow } = useScrolled();
const pageOf = () => screen.value?.querySelector(".kit-page");

/** The page of a tab that was just picked comes in. */
function comeIn() {
  if (!isCalm()) {
    pageOf()?.animate(
      [
        { opacity: 0.2, transform: "scale(0.985)" },
        { opacity: 1, transform: "scale(1)" },
      ],
      { duration: 200, easing: "ease-out" },
    );
  }
}

/** Goes to the top; the rows travel the way. */
function goToTop() {
  const page = pageOf();

  if (!page || page.scrollTop <= 4) {
    return;
  }

  const way = Math.min(page.scrollTop, FARTHEST_PX);
  page.scrollTop = 0;

  if (!isCalm()) {
    for (const part of page.children) {
      part.animate([{ transform: `translateY(${-way}px)` }, { transform: "translateY(0)" }], {
        ...curve(0.45, 1, 0),
        composite: "add",
      });
    }
  }
}

defineExpose({ comeIn, goToTop });
</script>

<template>
  <div ref="screen" class="kit-screen kit-screen-tab">
    <kit-bar :scrolled="scrolled">
      <h1 class="kit-bar-names kit-bar-title">{{ title }}</h1>
      <slot name="state" />
    </kit-bar>
    <k-page class="kit-page" @scroll.passive="follow">
      <slot />
    </k-page>
  </div>
</template>
