// Runs before the page is drawn, so the saved look is there from the first frame.
window.applyLook = ({ theme, mode, clear }) => {
  const root = document.documentElement;
  Object.assign(root.dataset, { theme, mode });
  // Unset until the slider is used, so each theme keeps its own usual amount.
  if (clear === null || clear === undefined) { delete root.dataset.clear; root.style.removeProperty('--chosen'); }
  else { root.dataset.clear = clear; root.style.setProperty('--chosen', clear / 100); }
};
if (window.__LOOK__) window.applyLook(window.__LOOK__);
