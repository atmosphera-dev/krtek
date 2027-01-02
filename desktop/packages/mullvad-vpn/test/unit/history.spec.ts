import { beforeEach, describe, expect, it, vi } from 'vitest';

import History from '../../src/renderer/lib/history';
import { leaveGuard } from '../../src/renderer/lib/krtek/leave-guard';
import { RoutePath } from '../../src/shared/routes';

const BASE_PATH = RoutePath.launch;
const FIRST_PATH = RoutePath.main;
const SECOND_PATH = RoutePath.settings;
const THIRD_PATH = RoutePath.vpnSettings;
const FOURTH_PATH = RoutePath.userInterfaceSettings;
const FIFTH_PATH = RoutePath.splitTunneling;

describe('History', () => {
  let history: History;

  beforeEach(() => {
    history = new History(BASE_PATH);
    history.push(FIRST_PATH);
    history.push(SECOND_PATH);
    history.push(THIRD_PATH);
    history.push(FOURTH_PATH);
  });

  it('should start at the correct location', () => {
    const history2 = new History(BASE_PATH);

    expect(history2.location.pathname).to.equal(BASE_PATH);
    expect(history2.length).to.equal(1);
    expect(history.location.pathname).to.equal(FOURTH_PATH);
    expect(history.length).to.equal(5);
  });

  it('should pop', () => {
    history.pop();
    expect(history.location.pathname).to.equal(THIRD_PATH);
    expect(history.length).to.equal(4);
  });

  it('should fail to pop', () => {
    history.pop();
    history.pop();
    history.pop();
    history.pop();

    expect(history.location.pathname).to.equal(BASE_PATH);
    expect(history.length).to.equal(1);

    history.pop();

    expect(history.location.pathname).to.equal(BASE_PATH);
    expect(history.length).to.equal(1);
  });

  it('should push', () => {
    history.push(FIFTH_PATH);
    expect(history.location.pathname).to.equal(FIFTH_PATH);
    expect(history.length).to.equal(6);
  });

  it('should forget locations but stay where it is', () => {
    history.forget((pathname) => pathname === SECOND_PATH || pathname === FOURTH_PATH);
    expect(history.location.pathname).to.equal(FOURTH_PATH);
    expect(history.length).to.equal(4);

    history.pop();
    expect(history.location.pathname).to.equal(THIRD_PATH);
    history.pop();
    expect(history.location.pathname).to.equal(FIRST_PATH);
  });

  it('should go backward to base path', () => {
    history.pop(true);
    expect(history.location.pathname).to.equal(BASE_PATH);
    expect(history.length).to.equal(1);
  });

  it('should reset entries with path', () => {
    history.reset(THIRD_PATH);
    expect(history.location.pathname).to.equal(THIRD_PATH);
    expect(history.length).to.equal(1);
  });

  it('should let an editor ask before it is left', () => {
    let leave: (() => void) | undefined;
    const stopAsking = leaveGuard.protect((question) => (leave = question));
    for (const go of [() => history.push(FIFTH_PATH), () => history.pop()]) {
      go();
      expect(history.location.pathname).to.equal(FOURTH_PATH);
    }
    stopAsking();
    leave?.();
    expect(history.location.pathname).to.equal(THIRD_PATH);
  });

  it('should not ask when the page can not stay', () => {
    const ask = vi.fn();
    const stopAsking = leaveGuard.protect(ask);
    history.reset(BASE_PATH);
    stopAsking();
    expect(ask).not.toHaveBeenCalled();
    expect(history.location.pathname).to.equal(BASE_PATH);
  });

  it('should add a listener', () => {
    const listenerA = vi.fn();
    history.listen(listenerA);
    history.pop();
    history.push(FIFTH_PATH);

    const listenerB = vi.fn();
    history.listen(listenerB);
    history.pop(true);
    history.push(FIRST_PATH);

    expect(listenerA).toHaveBeenCalledTimes(4);
    expect(listenerB).toHaveBeenCalledTimes(2);
  });

  it('should remove a listener', () => {
    const listenerA = vi.fn();
    const removeListenerA = history.listen(listenerA);
    history.pop();
    history.push(FIFTH_PATH);

    const listenerB = vi.fn();
    history.listen(listenerB);
    history.pop(true);

    removeListenerA();
    history.push(FIRST_PATH);
    history.reset(SECOND_PATH);

    expect(listenerA).toHaveBeenCalledTimes(3);
    expect(listenerB).toHaveBeenCalledTimes(3);
  });
});
