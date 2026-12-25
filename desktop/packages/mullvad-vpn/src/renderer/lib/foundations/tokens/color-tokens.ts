import { krtekPalette } from './krtek-tokens';

// Mullvad's names with the colors of Krtek's palette, so that the inherited screens match. The names
// say where a color is used, not what it looks like: `darkBlue` is the background, `blue` a surface,
// `green` what is on or positive and `red` what is off or negative.
export const colorTokens = {
  ...krtekPalette,

  white: 'rgb(245, 239, 230)',
  whiteAlpha80: 'rgba(245, 239, 230, 0.8)',
  whiteAlpha60: 'rgb(165, 155, 143)',
  whiteAlpha40: 'rgba(245, 239, 230, 0.4)',
  whiteAlpha20: 'rgba(245, 239, 230, 0.2)',

  black: 'rgb(0, 0, 0)',
  blackAlpha50: 'rgba(0, 0, 0, 0.5)',

  red: 'rgb(242, 167, 154)',
  newRed: 'rgb(242, 167, 154)',
  redAlpha40: 'rgba(242, 167, 154, 0.4)',
  red80: 'rgb(214, 148, 137)',
  red40: 'rgb(122, 84, 77)',

  green: 'rgb(243, 193, 46)',
  greenAlpha40: 'rgba(243, 193, 46, 0.4)',
  green80: 'rgb(214, 170, 41)',
  green40: 'rgb(122, 97, 23)',

  yellow: 'rgb(243, 193, 46)',
  fur: 'rgb(210, 148, 59)',
  nose: 'rgb(255, 205, 134)',
  blue: 'rgb(34, 31, 27)',
  darkBlue: 'rgb(0, 0, 0)',

  dark: 'rgba(78, 73, 73)',
  darkerBlue50: 'rgba(20, 18, 15)',
  darkerBlue50Alpha80: 'rgba(20, 18, 15, 0.8)',
  darkerBlue10: 'rgba(10, 9, 8)',
  darkerBlue10Alpha80: 'rgba(10, 9, 8, 0.8)',
  darkerBlue10Alpha40: 'rgba(10, 9, 8, 0.4)',

  blue10: 'rgb(14, 12, 10)',
  blue20: 'rgb(20, 18, 15)',
  blue40: 'rgb(28, 25, 21)',
  blue50: 'rgb(29, 26, 22)',
  blue60: 'rgb(31, 28, 24)',
  blue80: 'rgb(46, 42, 36)',

  whiteOnDarkBlue5: 'rgb(20, 18, 15)',
  whiteOnDarkBlue10: 'rgb(34, 31, 27)',
  whiteOnDarkBlue20: 'rgb(58, 52, 44)',
  whiteOnDarkBlue40: 'rgb(84, 76, 64)',
  whiteOnDarkBlue50: 'rgb(110, 101, 91)',
  whiteOnDarkBlue60: 'rgb(165, 155, 143)',
  whiteOnDarkBlue80: 'rgb(213, 205, 195)',

  whiteOnBlue5: 'rgb(40, 37, 32)',
  whiteOnBlue10: 'rgb(46, 42, 36)',
  whiteOnBlue20: 'rgb(58, 52, 44)',
  whiteOnBlue40: 'rgb(110, 101, 91)',
  whiteOnBlue50: 'rgb(138, 128, 117)',
  whiteOnBlue60: 'rgb(165, 155, 143)',
  whiteOnBlue80: 'rgb(213, 205, 195)',

  chalk: 'rgb(245, 239, 230)',
  chalkAlpha80: 'rgba(245, 239, 230, 0.8)',
  chalkAlpha40: 'rgba(245, 239, 230, 0.4)',
  chalk80: 'rgb(213, 205, 195)',

  transparent: 'transparent',
} as const;
