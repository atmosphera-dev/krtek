import * as grpc from '@grpc/grpc-js';
import { Empty } from 'google-protobuf/google/protobuf/empty_pb.js';
import { StringValue } from 'google-protobuf/google/protobuf/wrappers_pb.js';
import {
  ManagementServiceClient,
  ManagementServiceService,
} from 'management-interface/management-interface';
import * as grpcTypes from 'management-interface/management-interface/grpc-types';
import { afterEach, describe, expect, it, vi } from 'vitest';

import Account from '../../src/main/account';
import { DaemonRpc } from '../../src/main/daemon-rpc';

type Handler = (event: unknown, argument: unknown) => Promise<unknown>;
type Reply<T> = (error: Partial<grpc.ServiceError> | null, response?: T) => void;

const { handlers } = vi.hoisted(() => ({ handlers: new Map<string, unknown>() }));

vi.mock('electron', () => ({
  // Skips the check that an administrator owns the socket.
  app: { commandLine: { hasSwitch: () => true } },
  ipcMain: {
    handle: (event: string, handler: unknown) => handlers.set(event, handler),
    on: () => {},
  },
}));

const CONFIRMED_NUMBER = '1234123412341234';
const OTHER_NUMBER = '4321432143214321';

let address = '';

class TestDaemonRpc extends DaemonRpc {
  public createClient() {
    return new ManagementServiceClient(address, grpc.credentials.createInsecure());
  }
}

describe('Deleting an account in the main process', () => {
  let server: grpc.Server;
  let rpc: DaemonRpc;
  let account: Account;
  let deletedNumbers: string[];

  const start = async (error: Partial<grpc.ServiceError> | null) => {
    deletedNumbers = [];
    server = new grpc.Server();
    server.addService(ManagementServiceService, {
      deleteAccount: (call: { request: StringValue }, reply: Reply<Empty>) => {
        deletedNumbers.push(call.request.getValue());
        reply(error, new Empty());
      },
      getAccountHistory: (_call: unknown, reply: Reply<grpcTypes.AccountHistory>) =>
        reply(null, new grpcTypes.AccountHistory()),
      getAccountData: (_call: unknown, reply: Reply<never>) =>
        reply({ code: grpc.status.UNAUTHENTICATED }),
    } as unknown as grpc.UntypedServiceImplementation);
    const port = await new Promise<number>((resolve, reject) =>
      server.bindAsync('127.0.0.1:0', grpc.ServerCredentials.createInsecure(), (error, port) =>
        error ? reject(error) : resolve(port),
      ),
    );
    address = `127.0.0.1:${port}`;
    rpc = new TestDaemonRpc();
    await rpc.connect();

    account = new Account(
      {
        onDeviceEvent: vi.fn(),
        getTunnelState: () => ({ state: 'disconnected', lockedDown: false }),
        getLocale: () => 'en',
        notify: vi.fn(),
        closeNotificationsInCategory: vi.fn(),
      },
      rpc,
    );
    account.registerIpcListeners();
  };

  /** What the window asks for, with the number that the user typed. */
  const deleteAccount = (accountNumber: string) =>
    (handlers.get('account-delete') as Handler)({}, accountNumber);

  afterEach(() => {
    rpc.disconnect();
    server.forceShutdown();
  });

  it('should send exactly the number that the user confirmed', async () => {
    await start(null);
    // Someone has logged in to another account since.
    account.handleDeviceEvent({
      type: 'logged in',
      deviceState: { type: 'logged in', accountAndDevice: { accountNumber: OTHER_NUMBER } },
    });

    expect(await deleteAccount(CONFIRMED_NUMBER)).toEqual({
      type: 'success',
      value: { type: 'success' },
    });
    expect(deletedNumbers).toEqual([CONFIRMED_NUMBER]);
  });

  it.each([
    ['that the daemon has another account', grpc.status.INVALID_ARGUMENT, 'number-differs'],
    ['that nothing was sent', grpc.status.UNAVAILABLE, 'unreachable'],
    ['that the account may be deleted', grpc.status.DEADLINE_EXCEEDED, 'unknown'],
    ['any other failure', grpc.status.UNKNOWN, 'failed'],
  ])('should tell %s', async (_name, code, error) => {
    await start({ code });
    expect(await deleteAccount(CONFIRMED_NUMBER)).toEqual({
      type: 'success',
      value: { type: 'error', error },
    });
    expect(deletedNumbers).toEqual([CONFIRMED_NUMBER]);
  });
});
