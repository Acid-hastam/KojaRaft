/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        obsidian: {
          950: '#060709',
          900: '#090A0E', // Pure dark obsidian background
          850: '#0D0F14',
          800: '#111319', // Card background
          750: '#161922',
          700: '#1C202C',
        },
        cyan: {
          electric: '#0088cc',
          neon: '#38bdf8',
          glow: '#0ea5e9',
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
