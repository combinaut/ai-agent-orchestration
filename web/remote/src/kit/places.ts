import { onBeforeUnmount } from "vue";

/** Scroll places by the name of their page. */
export type Places = Map<string, number>;

interface Kept {
  places: () => Places | undefined;
  /** The name of the page, or nothing while none is open. */
  name: () => string | undefined;
  scroller: () => Element | null | undefined;
}

/** Keeps the scroll place of a page while its tab is away. */
export function useKeptPlace({ places, name, scroller }: Kept) {
  onBeforeUnmount(function keep() {
    const page = name();
    const part = scroller();

    if (page !== undefined && part) {
      places()?.set(page, part.scrollTop);
    }
  });

  /** Puts the page back at its place once, and says whether it had one. */
  return function putBack() {
    const page = name();
    const place = page === undefined ? undefined : places()?.get(page);
    const part = scroller();

    if (page === undefined || place === undefined || !part) {
      return false;
    }

    places()?.delete(page);
    part.scrollTop = place;

    return true;
  };
}
