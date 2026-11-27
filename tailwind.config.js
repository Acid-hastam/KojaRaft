/** @type {import('tailwindcss').Config} */
export default {
  darkMode: 'class',
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        obsidian: {
          950: '#08090C',
          900: '#0B0E14',
          850: '#0D1017',
          800: '#121622',
          750: '#141824',
          700: '#1E2538',
        },
        cyan: {
          electric: '#0284C7',
          neon: '#38BDF8',
          glow: '#67E8F9',
        },
      },
      fontFamily: {
        sans: [
          'Inter',
          '-apple-system',
          'BlinkMacSystemFont',
          '"Segoe UI"',
          'Roboto',
          'sans-serif',
        ],
        mono: [
          '"JetBrains Mono"',
          '"Fira Code"',
          'Consolas',
          'monospace',
        ],
      },
    },
  },
  plugins: [],
}
