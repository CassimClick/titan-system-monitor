// Runs before the page is drawn, so the saved theme is there from the first frame.
Object.assign(document.documentElement.dataset, window.__LOOK__ ?? {});
