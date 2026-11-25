import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

const invokeMock = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('react-hot-toast', () => ({ default: { success: vi.fn(), error: vi.fn() } }));

import { KicadLibraryPicker } from '../KicadLibraryPicker';

describe('KicadLibraryPicker', () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it('lists libraries from the catalog and imports only the selected ones', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === 'list_kicad_libraries') {
        return { symbols: ['Device', 'Amplifier'], footprints: ['Resistor_SMD'] };
      }
      if (cmd === 'download_kicad_libraries') return 'Successfully imported 3 components';
      return undefined;
    });
    const onImported = vi.fn();
    const onClose = vi.fn();
    render(<KicadLibraryPicker open onClose={onClose} onImported={onImported} />);

    await screen.findByText('Device');
    expect(screen.getByText('Amplifier')).toBeInTheDocument();
    expect(screen.getByText('Resistor_SMD')).toBeInTheDocument();

    const importButton = screen.getByRole('button', { name: 'Import selected' });
    expect(importButton).toBeDisabled();

    fireEvent.click(screen.getByLabelText('Device'));
    fireEvent.click(screen.getByLabelText('Resistor_SMD'));
    expect(screen.getByText('2 selected')).toBeInTheDocument();
    fireEvent.click(importButton);

    await waitFor(() => expect(onImported).toHaveBeenCalled());
    expect(invokeMock).toHaveBeenCalledWith('download_kicad_libraries', {
      symbols: ['Device'],
      footprints: ['Resistor_SMD'],
    });
    expect(onClose).toHaveBeenCalled();
  });

  it('filters the list by name', async () => {
    invokeMock.mockResolvedValue({ symbols: ['Device', 'Amplifier'], footprints: [] });
    render(<KicadLibraryPicker open onClose={() => {}} onImported={() => {}} />);
    await screen.findByText('Device');

    fireEvent.change(screen.getByPlaceholderText('Filter libraries...'), { target: { value: 'amp' } });
    expect(screen.queryByText('Device')).not.toBeInTheDocument();
    expect(screen.getByText('Amplifier')).toBeInTheDocument();
  });

  it('shows the error when the library list cannot be loaded', async () => {
    invokeMock.mockRejectedValue('Failed to download symbols: network down');
    render(<KicadLibraryPicker open onClose={() => {}} onImported={() => {}} />);
    expect(await screen.findByText('Failed to download symbols: network down')).toBeInTheDocument();
  });

  it('sends the stop request while an import is running', async () => {
    let finish: (v: string) => void = () => {};
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === 'list_kicad_libraries') return Promise.resolve({ symbols: ['Device'], footprints: [] });
      if (cmd === 'download_kicad_libraries') return new Promise<string>((resolve) => { finish = resolve; });
      return Promise.resolve(undefined);
    });
    render(<KicadLibraryPicker open onClose={() => {}} onImported={() => {}} />);
    await screen.findByText('Device');
    fireEvent.click(screen.getByLabelText('Device'));
    fireEvent.click(screen.getByRole('button', { name: 'Import selected' }));

    fireEvent.click(await screen.findByRole('button', { name: 'Stop' }));
    expect(invokeMock).toHaveBeenCalledWith('cancel_kicad_download');
    finish('done');
  });
});
